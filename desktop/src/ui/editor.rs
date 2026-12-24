//! The image editor: tools, canvas and confirmation.
use super::{panel::pressed, render_image, theme::Icon, Cancel, Confirm, Finish, Redo, Undo};
use crate::{
    edit::{frame, Area, Color, Edit, History, Ink, Point, Tool},
    raster::{self, Raster, Source},
    state::{Action, Shared},
};
use gpui_kit::{
    base::ElementExt as _,
    component::{
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        scroll::ScrollableElement as _,
        v_flex, ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use std::{cell::Cell, rc::Rc, sync::Arc};

/// Emitted after the image reached the clipboard.
pub struct Copied;

struct Drag {
    start: Point,
    points: Vec<Point>,
}

/// Everything that decides the canvas pixels.
#[derive(PartialEq)]
struct Scene {
    area: Area,
    size: (u32, u32),
    edits: Vec<Edit>,
    pending: Option<Edit>,
}

/// Where the source appears for the current window and zoom.
struct Layout {
    area: Area,
    scale: f32,
    width: f32,
    height: f32,
}

const STROKES: [(&str, f32); 3] = [("小", 0.6), ("中", 1.), ("大", 1.7)];
const LABEL_LIMIT: usize = 200;
const STAGE_PADDING: f32 = 14.;
/// Larger canvases would exceed common texture limits.
const MAX_EDGE: f32 = 8192.;
const MAX_PIXELS: f32 = 8_000_000.;

pub struct Editor {
    core: Shared,
    id: u64,
    source: Option<Arc<Source>>,
    raster: Option<Raster>,
    rendered: Option<(Scene, Arc<RenderImage>)>,
    stage: Rc<Cell<Bounds<Pixels>>>,
    canvas: Rc<Cell<Bounds<Pixels>>>,
    zoom: f32,
    history: History,
    tool: Tool,
    color: Color,
    stroke: usize,
    label: Option<Point>,
    field: Entity<InputState>,
    selection: Option<Area>,
    sketch: Option<Edit>,
    drag: Option<Drag>,
    error: SharedString,
    busy: bool,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _field: Subscription,
}

impl EventEmitter<Copied> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Editor {
    pub fn new(core: Shared, id: u64, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("输入文字，点图调整位置")
                .validate(|text, _| text.chars().count() <= LABEL_LIMIT)
        });
        let changed = cx.subscribe(&field, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let load = core.clone();
        let source =
            cx.background_spawn(async move { Source::decode(load.source(id).ok()?.bytes()) });
        cx.background_spawn(async { raster::warm_up() }).detach();
        cx.spawn(async move |this, cx| {
            let source = source.await;
            this.update(cx, |this, cx| {
                match source.map(Arc::new) {
                    Some(source) => {
                        this.raster = Some(Raster::new(source.clone()));
                        this.source = Some(source);
                    }
                    None => this.error = "无法读取图片，请取消后重试".into(),
                }
                cx.notify();
            })
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            core,
            id,
            source: None,
            raster: None,
            rendered: None,
            stage: Default::default(),
            canvas: Default::default(),
            zoom: 1.,
            history: History::default(),
            tool: Tool::Arrow,
            color: Color::Red,
            stroke: 1,
            label: None,
            field,
            selection: None,
            sketch: None,
            drag: None,
            error: "".into(),
            busy: false,
            focus,
            scroll: ScrollHandle::new(),
            _field: changed,
        }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// Frees the canvas texture. Call before dropping the editor.
    pub fn release(&mut self, window: &mut Window) {
        if let Some((_, image)) = self.rendered.take() {
            let _ = window.drop_image(image);
        }
    }

    #[cfg(test)]
    pub fn edits(&self) -> &[Edit] {
        self.history.done()
    }

    #[cfg(test)]
    pub fn visible_area(&self) -> Area {
        self.area()
    }

    fn area(&self) -> Area {
        let full = self
            .raster
            .as_ref()
            .map_or(Area::of(1, 1), |raster| raster.full());
        frame(full, self.history.done())
    }

    fn layout(&self) -> Layout {
        let area = self.area();
        let stage = self.stage.get().size;
        let room = |edge: Pixels| (f32::from(edge) - STAGE_PADDING * 2.).max(1.);
        let fit = (room(stage.width) / area.width)
            .min(room(stage.height) / area.height)
            .min(2.);
        let scale = fit * self.zoom;
        Layout {
            area,
            scale,
            width: (area.width * scale).floor().max(1.),
            height: (area.height * scale).floor().max(1.),
        }
    }

    /// Stroke and label sizes grow with the image, so they look alike on any source.
    fn ink(&self, area: Area) -> (Ink, Ink) {
        let unit = (area.width.max(area.height) / 340.).max(1.) * STROKES[self.stroke].1;
        let ink = |size| Ink {
            color: self.color,
            size,
        };
        (ink(unit.round().max(1.)), ink((8. * unit).round().max(10.)))
    }

    /// The label or crop that Enter would apply.
    fn pending(&self, cx: &App) -> Option<Edit> {
        if let Some(at) = self.label {
            let text = self.field.read(cx).value().to_string();
            if !text.trim().is_empty() {
                let area = self.area();
                let ink = self.ink(area).1;
                return Some(Edit::Text {
                    at,
                    text,
                    area,
                    ink,
                });
            }
        }
        self.selection.map(Edit::Crop)
    }

    fn clear_pending(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.label.take().is_some() {
            self.field
                .update(cx, |field, cx| field.set_value("", window, cx));
            self.focus.focus(window, cx);
        }
        self.selection = None;
        self.sketch = None;
        self.drag = None;
        cx.notify();
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(edit) = self.pending(cx) {
            if matches!(edit, Edit::Crop(_)) {
                self.zoom = 1.;
            }
            self.history.push(edit);
        }
        self.clear_pending(window, cx);
    }

    fn choose(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        self.apply(window, cx);
        self.tool = tool;
        self.error = "".into();
    }

    fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.label.is_some() || self.selection.is_some() || self.sketch.is_some() {
            self.clear_pending(window, cx);
        } else {
            self.history.undo();
            cx.notify();
        }
    }

    fn redo(&mut self, cx: &mut Context<Self>) {
        if self.pending(cx).is_none() {
            self.history.redo();
            cx.notify();
        }
    }

    fn locate(&self, position: gpui_kit::Point<Pixels>) -> Point {
        let canvas = self.canvas.get();
        let offset = position - canvas.origin;
        self.area()
            .locate(offset.x / canvas.size.width, offset.y / canvas.size.height)
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.drag.is_some() {
            return;
        }
        self.error = "".into();
        let start = self.locate(event.position);
        if self.tool == Tool::Text {
            self.label = Some(start);
            self.field.update(cx, |field, cx| field.focus(window, cx));
        } else {
            self.focus.focus(window, cx);
            self.drag = Some(Drag {
                start,
                points: vec![start],
            });
        }
        // Pressing the canvas must not move focus to the editor behind it.
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn draw(&mut self, position: gpui_kit::Point<Pixels>, done: bool, cx: &mut Context<Self>) {
        let end = self.locate(position);
        let ink = self.ink(self.area()).0;
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        let start = drag.start;
        let area = Area::between(start, end);
        let edit = match self.tool {
            Tool::Pen => {
                drag.points.push(end);
                Some(Edit::Pen(drag.points.clone(), ink))
            }
            Tool::Arrow => (start != end).then_some(Edit::Arrow { start, end, ink }),
            Tool::Text => None,
            _ if area.is_empty() => None,
            Tool::Rect => Some(Edit::Rect(area, ink)),
            Tool::Ellipse => Some(Edit::Ellipse(area, ink)),
            Tool::Cover => Some(Edit::Cover(area)),
            Tool::Crop => Some(Edit::Crop(area)),
        };
        if done {
            self.drag = None;
            self.sketch = None;
            match edit {
                Some(Edit::Crop(area)) => self.selection = Some(area),
                Some(edit) => self.history.push(edit),
                None => {}
            }
        } else {
            self.sketch = edit;
        }
        cx.notify();
    }

    fn exit(&mut self, cx: &mut Context<Self>) {
        // A successful cancel removes this editor with the next snapshot.
        if let Err(e) = self.core.perform(Action::CancelEdit(self.id)) {
            self.error = e.into();
            cx.notify();
        }
    }

    /// Leaves the editor, asking first when there is something to lose.
    pub fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || window.has_active_dialog(cx) {
            return;
        }
        if self.history.done().is_empty() && self.pending(cx).is_none() {
            return self.exit(cx);
        }
        let editor = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            let editor = editor.clone();
            dialog
                .title("放弃本次编辑？")
                .w(px(340.))
                .close_button(false)
                .child("未复制的标注和裁切将丢失。")
                .footer(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        // First in line for focus, so Enter keeps the edit.
                        .child(
                            Button::new("keep")
                                .primary()
                                .label("继续编辑")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("discard")
                                .danger()
                                .outline()
                                .label("放弃编辑")
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let _ = editor.update(cx, |editor, cx| editor.exit(cx));
                                }),
                        ),
                )
        });
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else {
            return;
        };
        if self.busy || self.drag.is_some() {
            return;
        }
        let mut edits = self.history.done().to_vec();
        edits.extend(self.pending(cx));
        self.busy = true;
        self.error = "".into();
        cx.notify();
        let export = cx.background_spawn(async move {
            // An unchanged image keeps its original bytes.
            if edits.is_empty() {
                Ok(None)
            } else {
                source.export(&edits).map(Some)
            }
        });
        cx.spawn(async move |this, cx| {
            let result = export.await;
            this.update(cx, |this, cx| {
                match result.and_then(|png| this.core.commit_edit(this.id, png)) {
                    Ok(()) => cx.emit(Copied),
                    Err(e) => {
                        this.error = e.into();
                        this.busy = false;
                    }
                }
                cx.notify();
            })
        })
        .detach();
    }

    fn on_confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let typing = self.field.focus_handle(cx).is_focused(window);
        // Enter on a toolbar button presses it. An input method keeps its keys.
        if !(typing || self.focus.is_focused(window)) || self.field.read(cx).is_composing() {
            return cx.propagate();
        }
        if self.busy {
            return;
        }
        if self.label.is_some() || self.selection.is_some() {
            self.apply(window, cx);
        } else {
            self.copy(cx);
        }
    }

    fn on_cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if self.field.read(cx).is_composing() {
            return cx.propagate();
        }
        if self.busy {
            return;
        }
        if self.label.is_some() || self.selection.is_some() || self.drag.is_some() {
            self.clear_pending(window, cx);
        } else {
            self.cancel(window, cx);
        }
    }

    /// Redraws the canvas only when something visible changed.
    fn image(
        &mut self,
        layout: &Layout,
        window: &mut Window,
        cx: &App,
    ) -> Option<Arc<RenderImage>> {
        let density = window
            .scale_factor()
            .min((MAX_PIXELS / (layout.width * layout.height)).sqrt())
            .min(MAX_EDGE / layout.width.max(layout.height));
        let device = |edge: f32| (edge * density).round().max(1.) as u32;
        let scene = Scene {
            area: layout.area,
            size: (device(layout.width), device(layout.height)),
            edits: self.history.done().to_vec(),
            pending: self.sketch.clone().or_else(|| self.pending(cx)),
        };
        if let Some((current, image)) = &self.rendered {
            if *current == scene {
                return Some(image.clone());
            }
        }
        let pixels = self.raster.as_mut()?.preview(
            scene.area,
            scene.size,
            &scene.edits,
            scene.pending.as_ref(),
        )?;
        let image = render_image(pixels);
        if let Some((_, old)) = self.rendered.replace((scene, image.clone())) {
            let _ = window.drop_image(old);
        }
        Some(image)
    }

    fn toolbar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let labels = window.viewport_size().width > px(570.);
        let pending = self.pending(cx).is_some();
        let undoable =
            !self.history.done().is_empty() || self.label.is_some() || self.selection.is_some();
        h_flex()
            .h(px(43.))
            .flex_none()
            .px_2()
            .gap_0p5()
            .children(Tool::ALL.map(|tool| {
                let icon = match tool {
                    Tool::Arrow => Icon::ArrowUpRight,
                    Tool::Rect => Icon::Square,
                    Tool::Ellipse => Icon::Circle,
                    Tool::Pen => Icon::Pencil,
                    Tool::Text => Icon::Type,
                    Tool::Cover => Icon::SquareDashed,
                    Tool::Crop => Icon::Crop,
                };
                let active = self.tool == tool;
                Button::new(tool.label())
                    .ghost()
                    .compact()
                    .h(px(30.))
                    .icon(icon)
                    .tooltip(tool.label())
                    .accessibility_label(tool.label())
                    .when(active || labels, |button| button.label(tool.label()))
                    .map(|button| pressed(button, active, cx))
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, window, cx| this.choose(tool, window, cx)))
            }))
            .child(div().flex_1())
            .child(
                Button::new("undo")
                    .ghost()
                    .icon(Icon::Undo2)
                    .tooltip("撤销")
                    .disabled(self.busy || !undoable)
                    .on_click(cx.listener(|this, _, window, cx| this.undo(window, cx))),
            )
            .child(
                Button::new("redo")
                    .ghost()
                    .icon(Icon::Redo2)
                    .tooltip("重做")
                    .disabled(self.busy || !self.history.can_redo() || pending)
                    .on_click(cx.listener(|this, _, _, cx| this.redo(cx))),
            )
    }

    fn options(&self, area: Area, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = match self.sketch.clone().or_else(|| self.pending(cx)) {
            Some(Edit::Crop(area)) => area,
            _ => area,
        };
        let (width, height) = shown.pixels();
        let row = h_flex()
            .h(px(36.))
            .flex_none()
            .px_3()
            .gap_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground);
        let apply = |label: &'static str| {
            Button::new("apply")
                .small()
                .primary()
                .icon(Icon::Check)
                .label(label)
                .on_click(cx.listener(|this, _, window, cx| this.apply(window, cx)))
        };
        let row = if self.label.is_some() {
            row.child(
                Input::new(&self.field)
                    .id("label")
                    .small()
                    .flex_1()
                    .aria_label("标注文字"),
            )
            .child(
                Button::new("cancel-label")
                    .small()
                    .ghost()
                    .icon(Icon::X)
                    .tooltip("取消文字")
                    .on_click(cx.listener(|this, _, window, cx| this.clear_pending(window, cx))),
            )
            .child(apply("添加").disabled(self.pending(cx).is_none()))
        } else if self.tool == Tool::Crop {
            row.child("拖动框选保留范围")
                .when(self.selection.is_some(), |row| {
                    row.child(
                        Button::new("reselect")
                            .small()
                            .ghost()
                            .label("重选")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.clear_pending(window, cx)),
                            ),
                    )
                    .child(apply("应用裁切"))
                })
        } else if self.tool == Tool::Cover {
            row.child("拖动添加不透明色块，遮挡隐私信息")
        } else {
            row.child(h_flex().children(Color::ALL.map(|color| {
                let active = self.color == color;
                Button::new(color.label())
                    .small()
                    .ghost()
                    .compact()
                    .tooltip(color.label())
                    .accessibility_label(color.label())
                    .toggled(active)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.color = color;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .p(px(1.))
                            .rounded_full()
                            .border_2()
                            .border_color(if active {
                                cx.theme().foreground
                            } else {
                                cx.theme().transparent
                            })
                            .child(
                                div()
                                    .size_3()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .bg(rgb(color.rgb())),
                            ),
                    )
            })))
            .child(div().w_px().h_4().bg(cx.theme().border))
            .child(
                h_flex().children(STROKES.into_iter().enumerate().map(|(i, (name, size))| {
                    let active = self.stroke == i;
                    Button::new(name)
                        .small()
                        .ghost()
                        .compact()
                        .tooltip(name)
                        .accessibility_label(name)
                        .map(|button| pressed(button, active, cx))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.stroke = i;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .size(px(6. * size))
                                .rounded_full()
                                .bg(cx.theme().foreground),
                        )
                })),
            )
            .child(if self.tool == Tool::Text {
                "点击图片添加文字"
            } else {
                self.tool.label()
            })
        };
        row.when(self.label.is_none(), |row| row.child(div().flex_1()))
            .child(format!("{width} × {height}"))
    }

    fn stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = self.layout();
        let ready = self.stage.get().size.width > px(0.);
        let image = ready.then(|| self.image(&layout, window, cx)).flatten();
        let measured = self.stage.clone();
        let editor = cx.entity();
        let view = editor.downgrade();
        let bounds = self.canvas.clone();
        let checks = cx.theme().border;
        let stage = div()
            .id("stage")
            .size_full()
            .flex()
            .p(px(STAGE_PADDING))
            .overflow_scroll()
            .track_scroll(&self.scroll);
        let stage = match image {
            Some(image) => stage.child(
                div()
                    .id("canvas")
                    .test_support()
                    .flex_none()
                    .m_auto()
                    .w(px(layout.width))
                    .h(px(layout.height))
                    .shadow_sm()
                    .cursor(if self.tool == Tool::Text {
                        CursorStyle::IBeam
                    } else {
                        CursorStyle::Crosshair
                    })
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                    .child(
                        canvas(
                            move |area, _, _| bounds.set(area),
                            move |area, _, window, _| {
                                window.paint_quad(fill(area, checkerboard(checks, 7.)));
                                let _ = window.paint_image(
                                    area,
                                    area,
                                    Corners::default(),
                                    image,
                                    0,
                                    false,
                                );
                                // Registered on every frame: a quick drag can end before the next
                                // one, and a drag may continue outside the canvas.
                                let moved = view.clone();
                                window.on_mouse_event(
                                    move |event: &MouseMoveEvent, phase, _, cx| {
                                        if phase.bubble() {
                                            let _ = moved.update(cx, |this, cx| {
                                                this.draw(event.position, false, cx)
                                            });
                                        }
                                    },
                                );
                                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                                    if phase.bubble() && event.button == MouseButton::Left {
                                        let _ = view.update(cx, |this, cx| {
                                            this.draw(event.position, true, cx)
                                        });
                                    }
                                });
                            },
                        )
                        .size_full(),
                    ),
            ),
            None => stage.when(self.error.is_empty(), |stage| {
                stage
                    .text_color(cx.theme().muted_foreground)
                    .child("正在载入原图…")
            }),
        };
        div()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .on_prepaint(move |bounds, window, _| {
                if measured.replace(bounds).size != bounds.size {
                    // GPUI drops refresh requests made while it is drawing.
                    let editor = editor.clone();
                    window.on_next_frame(move |_, cx| editor.update(cx, |_, cx| cx.notify()));
                }
            })
            .child(stage)
            .scrollbar(
                &self.scroll,
                gpui_kit::component::scroll::ScrollbarAxis::Both,
            )
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (demo, recording) = {
            let model = self.core.lock();
            (model.demo, model.history.seen.is_some())
        };
        let percent = (self.layout().scale * 100.).round();
        let zoom = |id: &'static str, icon: Icon, tip: &'static str, next: f32| {
            Button::new(id)
                .ghost()
                .icon(icon)
                .tooltip(tip)
                .disabled(next == self.zoom)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.zoom = next;
                    cx.notify();
                }))
        };
        h_flex()
            .h(px(44.))
            .flex_none()
            .px_2()
            .gap_0p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(zoom(
                "zoom-out",
                Icon::Minus,
                "缩小",
                (self.zoom / 1.5).max(1.),
            ))
            .child(
                Button::new("fit")
                    .ghost()
                    .compact()
                    .w(px(52.))
                    .label(format!("{percent}%"))
                    .tooltip("适应窗口")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.zoom = 1.;
                        cx.notify();
                    })),
            )
            .child(zoom(
                "zoom-in",
                Icon::Plus,
                "放大",
                (self.zoom * 1.5).min(6.),
            ))
            .child(div().flex_1())
            .child(
                div()
                    .mr_2()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(if demo {
                        "演示模式"
                    } else if recording {
                        "复制后记录"
                    } else {
                        "仅复制"
                    }),
            )
            .child(
                Button::new("cancel")
                    .ghost()
                    .label("取消")
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.cancel(window, cx))),
            )
            .child(
                Button::new("finish")
                    .primary()
                    .icon(Icon::Copy)
                    .label(if self.busy {
                        "处理中…"
                    } else if demo {
                        "完成演示"
                    } else {
                        "完成并复制"
                    })
                    .child(super::panel::hint("↵", cx))
                    .disabled(self.busy || self.source.is_none())
                    .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
            )
    }
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let area = self.area();
        v_flex()
            .size_full()
            .key_context("ImageEditor")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_confirm))
            .on_action(cx.listener(Self::on_cancel))
            .on_action(cx.listener(|this, _: &Finish, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &Undo, window, cx| {
                if !this.busy {
                    this.undo(window, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &Redo, _, cx| {
                if !this.busy {
                    this.redo(cx)
                }
            }))
            .child(self.toolbar(window, cx))
            .child(self.options(area, cx))
            .when(!self.error.is_empty(), |view| {
                view.child(super::panel::notice(self.error.clone(), cx))
            })
            .child(self.stage(window, cx))
            .child(self.footer(cx))
    }
}
