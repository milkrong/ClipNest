//! The panel: search, history list, preview and confirmation pages.
use super::{
    editor::{Copied, Editor},
    render_image,
    settings::{Service, Update},
    theme::{self, Icon},
    Cancel, Confirm, Next, Previous,
};
use crate::{
    cast::{self, Status},
    raster,
    search::{self, filter, kind_label, Category, Query},
    state::{Action, Event, Shared, Snapshot},
    translate::Progress,
};
use clipnest::history::{self, Entry};
use gpui_kit::{
    base::{ElementExt as _, SelectableText},
    component::{
        alert::Alert,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        scroll::ScrollableElement as _,
        v_flex, ActiveTheme as _, Disableable as _, Icon as Glyph, Selectable as _, Sizable as _,
        StyledExt as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use image::RgbaImage;
use std::{cell::Cell, collections::HashMap, rc::Rc, sync::Arc, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    List,
    Settings,
    Clear,
    Storage,
    Share(u64),
    Translate,
}

impl Page {
    fn back(self) -> Self {
        match self {
            Self::Clear | Self::Storage => Self::Settings,
            _ => Self::List,
        }
    }
}

/// Longer texts are cut in the preview only.
const PREVIEW_LIMIT: usize = 12_000;
const SEARCH_DELAY: Duration = Duration::from_millis(300);

/// The decoded image beside the list, and its copy at the current size.
struct Preview {
    id: u64,
    pixels: RgbaImage,
    fitted: Option<((u32, u32), Arc<RenderImage>)>,
}

pub struct Panel {
    pub(super) core: Shared,
    pub(super) data: Snapshot,
    pub(super) page: Page,
    pub(super) update: Update,
    pub(super) model_help: bool,
    pub(super) mcp_help: bool,
    pub(super) service: Service,
    /// The translation page that was opened last.
    translated: Option<u64>,
    search: Entity<InputState>,
    placeholder: &'static str,
    category: Category,
    rows: Vec<Arc<Entry>>,
    selected: Option<u64>,
    use_semantic: bool,
    ranked: Option<(Query, Vec<u64>)>,
    ranking: Option<Task<()>>,
    pub(super) error: String,
    thumbs: HashMap<u64, Arc<RenderImage>>,
    preview: Option<Preview>,
    picture: Rc<Cell<Bounds<Pixels>>>,
    previewing: Option<(u64, Task<()>)>,
    editor: Option<Entity<Editor>>,
    focus: FocusHandle,
    list: ScrollHandle,
    pub(super) settings: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl Panel {
    #[cfg(feature = "glass")]
    pub fn glass_share(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.open(Page::Share(id), window, cx);
    }
    #[cfg(feature = "glass")]
    pub fn glass_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open(Page::Settings, window, cx);
    }
    pub fn new(core: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.subscribe_in(&search, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.selected = None;
                    this.refilter(true, window, cx);
                }
            }),
            cx.observe_window_appearance(window, |_, window, cx| theme::sync(window, cx)),
            // Login items and storage can change while another app is in front.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.reload(window, cx);
                }
            }),
        ];
        theme::sync(window, cx);
        let core_online = core.lock().online.clone();
        let mut panel = Self {
            core,
            data: Snapshot::default(),
            page: Page::List,
            update: Update::Idle,
            model_help: false,
            mcp_help: false,
            service: Service::new(core_online, window, cx),
            translated: None,
            search,
            placeholder: "",
            category: Category::All,
            rows: Vec::new(),
            selected: None,
            use_semantic: true,
            ranked: None,
            ranking: None,
            error: String::new(),
            thumbs: HashMap::new(),
            preview: None,
            picture: Default::default(),
            previewing: None,
            editor: None,
            focus: cx.focus_handle(),
            list: ScrollHandle::new(),
            settings: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        panel.reload(window, cx);
        panel.focus_search(window, cx);
        panel
    }

    #[cfg(test)]
    pub(super) fn editor(&self) -> Option<Entity<Editor>> {
        self.editor.clone()
    }

    /// Restore the current translation, including pending OCR and downloads.
    pub fn opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset(window, cx);
        self.translated = None;
        self.reload(window, cx);
    }

    /// The window's close button hides the panel or leaves the editor.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.editor {
            Some(editor) => editor
                .clone()
                .update(cx, |editor, cx| editor.cancel(window, cx)),
            None => self.core.send(Event::Hide),
        }
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pending = self.data.pending;
        self.data = self.core.snapshot();
        self.sync_editor(window, cx);
        self.sync_translation(window, cx);
        let placeholder = if self.semantic() {
            "关键词或语义搜索"
        } else {
            "搜索剪贴板或图中文字"
        };
        if self.placeholder != placeholder {
            self.placeholder = placeholder;
            self.search.update(cx, |search, cx| {
                search.set_placeholder(placeholder, window, cx);
            });
        }
        // Thumbnails are kept outside GPUI's image cache, which never evicts.
        let items = &self.data.items;
        self.thumbs.retain(|id, image| {
            let kept = items.iter().any(|e| e.id == *id);
            if !kept {
                let _ = window.drop_image(image.clone());
            }
            kept
        });
        for entry in &self.data.items {
            if self.thumbs.contains_key(&entry.id) {
                continue;
            }
            let image = entry
                .thumb
                .as_deref()
                .and_then(history::thumb_png)
                .and_then(|png| history::decode(&png));
            if let Some(image) = image {
                self.thumbs
                    .insert(entry.id, render_image(image.into_rgba8()));
            }
        }
        self.refilter(self.data.pending != pending, window, cx);
    }

    fn sync_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.editor.as_ref().map(|editor| editor.read(cx).id());
        if current == self.data.editing {
            return;
        }
        if let Some(editor) = self.editor.take() {
            editor.update(cx, |editor, _| editor.release(window));
            self.focus_search(window, cx);
        }
        if let Some(id) = self.data.editing {
            let editor = cx.new(|cx| Editor::new(self.core.clone(), id, window, cx));
            cx.subscribe_in(&editor, window, |this, _, _: &Copied, window, cx| {
                this.opened(window, cx)
            })
            .detach();
            self.editor = Some(editor);
        }
    }

    /// Opens the page for a new translation.
    fn sync_translation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.data.translation.as_ref().map(|t| t.page);
        if page.is_some() && page != self.translated {
            self.open(Page::Translate, window, cx);
        }
        self.translated = page;
    }

    pub(super) fn semantic(&self) -> bool {
        self.data.semantic && self.use_semantic
    }

    fn query(&self, cx: &App) -> Option<Query> {
        Query::new(&self.search.read(cx).value())
    }

    /// Recomputes the visible rows. `rank` also schedules a semantic search.
    fn refilter(&mut self, rank: bool, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.query(cx);
        let wanted = query.clone().filter(|_| self.semantic());
        if wanted.is_none() {
            self.ranked = None;
            self.ranking = None;
        } else if rank {
            self.rank(wanted.clone(), window, cx);
        }
        let ranked = match (&self.ranked, &wanted) {
            (Some((query, ids)), Some(wanted)) if query == wanted => ids.as_slice(),
            _ => &[],
        };
        self.rows = filter(&self.data.items, self.category, query.as_ref(), ranked);
        self.show_selection(window, cx);
    }

    fn rank(&mut self, query: Option<Query>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(query) = query else { return };
        let core = self.core.clone();
        // Replacing the task cancels the previous search.
        self.ranking = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SEARCH_DELAY).await;
            let search = query.clone();
            let result = cx
                .background_spawn(async move { core.ranked(&search) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let ids = result.unwrap_or_else(|e| {
                    this.error = e;
                    Vec::new()
                });
                this.ranked = Some((query, ids));
                this.refilter(false, window, cx);
            });
        }));
    }

    fn searching(&self, cx: &App) -> bool {
        self.semantic()
            && self.query(cx).is_some_and(|query| {
                self.ranked
                    .as_ref()
                    .is_none_or(|(ranked, _)| *ranked != query)
            })
    }

    fn current(&self) -> Option<Arc<Entry>> {
        let at = search::selected(&self.rows, self.selected, 0)?;
        Some(self.rows[at].clone())
    }

    /// Scrolls to the selected row and loads its image.
    fn show_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if let Some(at) = search::selected(&self.rows, self.selected, 0) {
            self.list.scroll_to_item(at);
        }
        let image = self.current().filter(|e| e.kind != "text").map(|e| e.id);
        let shown = self.preview.as_ref().map(|preview| preview.id);
        if image == shown {
            return;
        }
        if let Some((_, old)) = self.preview.take().and_then(|p| p.fitted) {
            let _ = window.drop_image(old);
        }
        let Some(id) = image else {
            self.previewing = None;
            return;
        };
        if self
            .previewing
            .as_ref()
            .is_some_and(|(other, _)| *other == id)
        {
            return;
        }
        let core = self.core.clone();
        let task = cx.spawn(async move |this, cx| {
            let image = cx.background_spawn(async move { core.preview(id) }).await;
            let _ = this.update(cx, |this, cx| {
                this.preview = image.map(|pixels| Preview {
                    id,
                    pixels,
                    fitted: None,
                });
                this.previewing = None;
                cx.notify();
            });
        });
        self.previewing = Some((id, task));
    }

    /// Resizes the preview to its frame. The GPU alone would drop pixels and
    /// make small text ragged.
    fn fit_picture(&mut self, window: &mut Window) {
        let frame = self.picture.get().size;
        let density = window.scale_factor();
        let Some(preview) = self.preview.as_mut() else {
            return;
        };
        let (width, height) = preview.pixels.dimensions();
        let scale = (f32::from(frame.width) / width as f32)
            .min(f32::from(frame.height) / height as f32)
            * density;
        let scale = scale.min(1.);
        if scale <= 0. {
            return;
        }
        let edge = |length: u32| ((length as f32 * scale).round() as u32).max(1);
        let size = (edge(width), edge(height));
        if preview.fitted.as_ref().is_some_and(|(s, _)| *s == size) {
            return;
        }
        let Some(image) = raster::fit(&preview.pixels, size) else {
            return;
        };
        if let Some((_, old)) = preview.fitted.replace((size, render_image(image))) {
            let _ = window.drop_image(old);
        }
    }

    fn select(&mut self, id: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = id;
        self.show_selection(window, cx);
    }

    fn step(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::List {
            return;
        }
        let row = search::selected(&self.rows, self.selected, step);
        self.select(row.map(|at| self.rows[at].id), window, cx);
        self.focus_search(window, cx);
    }

    fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_none() {
            self.search
                .update(cx, |search, cx| search.focus(window, cx));
        }
    }

    fn set_query(&mut self, text: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.set_value(text, window, cx));
        self.selected = None;
        self.refilter(true, window, cx);
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page = Page::List;
        self.category = Category::All;
        self.error.clear();
        self.set_query("", window, cx);
        self.focus_search(window, cx);
    }

    pub(super) fn open(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        if page == Page::List {
            self.focus_search(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Translate {
            self.act(Action::CloseTranslation, window, cx);
        }
        self.open(self.page.back(), window, cx);
    }

    pub(super) fn act(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        self.error.clear();
        match self.core.perform(action) {
            Err(e) => self.error = e,
            Ok(()) => match action {
                Action::Persist(_) => self.open(Page::Settings, window, cx),
                Action::Share(..) => self.open(Page::List, window, cx),
                Action::Semantic(true) => self.use_semantic = true,
                Action::Copy(_) | Action::CopyText(_) | Action::CopyTranslation | Action::Clear => {
                    self.reset(window, cx)
                }
                Action::Remove(_) | Action::Toggle => self.focus_search(window, cx),
                _ => {}
            },
        }
        self.reload(window, cx);
    }

    fn on_cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.read(cx).is_composing() {
            cx.propagate();
        } else if self.page != Page::List {
            self.go_back(window, cx);
        } else if !self.search.read(cx).value().is_empty() {
            self.set_query("", window, cx);
        } else {
            self.core.send(Event::Hide);
        }
    }

    fn on_confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let search = self.search.read(cx);
        let on_list = self.page == Page::List
            && (search.focus_handle(cx).is_focused(window) || self.focus.is_focused(window));
        if self.page == Page::Translate && self.focus.is_focused(window) {
            let done = self
                .data
                .translation
                .as_ref()
                .is_some_and(|t| matches!(t.progress, Progress::Done(_)));
            if done {
                self.act(Action::CopyTranslation, window, cx);
            }
            return;
        }
        // Enter on a button presses it. An input method keeps its keys.
        match self.current() {
            Some(entry) if on_list && !search.is_composing() => {
                self.act(Action::Copy(entry.id), window, cx)
            }
            _ => cx.propagate(),
        }
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let demo = self.data.demo.then(|| {
            div()
                .flex_none()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("演示模式")
        });
        let bar = h_flex()
            .h(px(48.))
            .flex_none()
            .px_2p5()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border);
        if self.page != Page::List {
            let back = self.page.back();
            return bar
                .child(
                    Button::new("back")
                        .ghost()
                        .icon(Icon::ArrowLeft)
                        .label(if back == Page::Settings {
                            "返回设置"
                        } else {
                            "返回历史"
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.go_back(window, cx);
                        })),
                )
                .child(div().flex_1())
                .children(demo);
        }
        let semantic = self.semantic();
        let has_query = !self.search.read(cx).value().is_empty();
        let (keys, cast_keys) = (shortcut("A"), shortcut("R"));
        bar.child(
            Input::new(&self.search)
                .id("search")
                .appearance(false)
                .flex_1()
                .px_1()
                .aria_label("搜索")
                .prefix(
                    Glyph::new(Icon::Search)
                        .text_color(cx.theme().muted_foreground)
                        .mr_1(),
                )
                .suffix(
                    h_flex()
                        .gap_0p5()
                        .when(self.data.semantic, |row| {
                            row.child(
                                Button::new("semantic")
                                    .ghost()
                                    .small()
                                    .icon(Icon::Sparkles)
                                    .when(semantic, |button| button.label("语义"))
                                    .accessibility_label("语义检索")
                                    .map(|button| pressed(button, semantic, cx))
                                    .tooltip(if semantic {
                                        "语义检索已开启，点击仅用关键词"
                                    } else {
                                        "启用语义检索"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.use_semantic = !this.use_semantic;
                                        this.selected = None;
                                        this.reload(window, cx);
                                        this.refilter(true, window, cx);
                                        this.focus_search(window, cx);
                                    })),
                            )
                        })
                        .when(has_query, |row| {
                            row.child(
                                Button::new("clear-search")
                                    .ghost()
                                    .small()
                                    .icon(Icon::X)
                                    .tooltip("清除搜索")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.set_query("", window, cx);
                                        this.focus_search(window, cx);
                                    })),
                            )
                        }),
                ),
        )
        .children(demo)
        .child(
            Button::new("capture")
                .secondary()
                .outline()
                .icon(Icon::Scan)
                .label("截图")
                .child(hint(&keys, cx))
                .tooltip(if self.data.demo {
                    "使用示例图片模拟截图".to_owned()
                } else {
                    format!("选区截图 {keys}")
                })
                .on_click(cx.listener(|this, _, _, _| this.core.send(Event::Capture))),
        )
        .child(
            Button::new("translate-shot")
                .secondary()
                .outline()
                .icon(Icon::Languages)
                .accessibility_label("截图翻译")
                .tooltip(format!("截图翻译 {}", shortcut("F")))
                .on_click(cx.listener(|this, _, _, _| this.core.send(Event::Translate))),
        )
        .child({
            let casting = self.data.cast != Status::Idle;
            Button::new("cast")
                .secondary()
                .outline()
                .icon(if casting {
                    Glyph::new(Icon::CircleStop).text_color(cx.theme().danger)
                } else {
                    Glyph::new(Icon::Video)
                })
                .accessibility_label(if casting { "停止录屏" } else { "录屏" })
                .tooltip(format!(
                    "{} {cast_keys}",
                    if casting {
                        "停止录屏"
                    } else {
                        "录屏，拖动框选或单击选择"
                    }
                ))
                .disabled(self.data.cast == Status::Saving)
                .on_click(cx.listener(|this, _, _, _| this.core.send(Event::Cast)))
        })
        .child(
            Button::new("settings")
                .ghost()
                .icon(Icon::Settings)
                .tooltip("设置")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open(Page::Settings, window, cx);
                })),
        )
    }

    fn alert(&self, cx: &mut Context<Self>) -> Option<Alert> {
        let message = [&self.error, &self.data.notice, &self.data.conflict]
            .into_iter()
            .find(|text| !text.is_empty())?;
        // A shortcut conflict stays until it is resolved.
        let closable = !self.error.is_empty() || !self.data.notice.is_empty();
        Some(notice(message.clone(), cx).when(closable, |alert| {
            alert.on_close(cx.listener(|this, _, window, cx| {
                this.act(Action::Dismiss, window, cx);
            }))
        }))
    }

    /// Offers the recording that was just saved.
    fn saved(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let saved = self.data.saved.as_ref()?;
        let button = |id, label, action| {
            Button::new(id)
                .small()
                .outline()
                .label(label)
                .on_click(cx.listener(move |this, _, window, cx| this.act(action, window, cx)))
        };
        Some(
            h_flex()
                .id("saved")
                .flex_none()
                .px_2p5()
                .py_1p5()
                .gap_2()
                .text_xs()
                .bg(cx.theme().accent)
                .text_color(cx.theme().accent_foreground)
                .child(Glyph::new(Icon::Video).small())
                .child(div().flex_1().min_w_0().truncate().child(format!(
                    "录屏已保存 · {} · {}",
                    cast::clock(saved.length),
                    cast::size(saved.bytes)
                )))
                .child(button("play-cast", "播放", Action::PlayCast))
                .child(button("reveal-cast", "打开位置", Action::RevealCast))
                .child(
                    Button::new("dismiss-cast")
                        .ghost()
                        .small()
                        .icon(Icon::X)
                        .tooltip("关闭提示")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.act(Action::Dismiss, window, cx);
                        })),
                ),
        )
    }

    fn row(&self, entry: &Arc<Entry>, active: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let id = entry.id;
        let text = entry.text.as_deref().unwrap_or_default();
        let title = text
            .trim_start()
            .lines()
            .next()
            .map(|line| line.chars().take(120).collect::<String>())
            .filter(|line| !line.trim().is_empty())
            .unwrap_or_else(|| {
                if entry.kind == "shot" {
                    "选区截图".into()
                } else {
                    "剪贴板图片".into()
                }
            });
        let muted = cx.theme().muted_foreground;
        let link = ["http://", "https://"].iter().any(|scheme| {
            text.get(..scheme.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
        });
        let leading = match self.thumbs.get(&id) {
            Some(thumb) => img(thumb.clone())
                .size(px(26.))
                .rounded(px(5.))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => h_flex()
                .size(px(26.))
                .justify_center()
                .child(
                    Glyph::new(if link { Icon::Link2 } else { Icon::Type })
                        .small()
                        .text_color(muted),
                )
                .into_any_element(),
        };
        let badge = |icon| Glyph::new(icon).xsmall().text_color(cx.theme().ring);
        h_flex()
            .id(("row", id))
            .role(Role::ListBoxOption)
            .aria_label(format!("{} {title}", kind_label(entry)))
            .aria_selected(active)
            .test_support()
            .h(px(39.))
            .flex_none()
            .mb_px()
            .px_2()
            .gap_2()
            .rounded(cx.theme().radius)
            .when(active, |row| {
                row.bg(cx.theme().accent)
                    .text_color(cx.theme().accent_foreground)
                    .font_semibold()
            })
            .when(!active, |row| {
                row.hover(|row| row.bg(cx.theme().list_hover))
            })
            .child(div().flex_none().child(leading))
            .child(div().flex_1().min_w_0().truncate().child(title))
            .when(entry.favorite, |row| row.child(badge(Icon::StarFill)))
            .when(entry.shared, |row| row.child(badge(Icon::Share2)))
            .child(
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(muted)
                    .child(clock(entry.time)),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    this.act(Action::Copy(id), window, cx);
                } else {
                    this.select(Some(id), window, cx);
                    this.focus_search(window, cx);
                }
            }))
    }

    fn sidebar(&self, current: Option<u64>, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .h_full()
            .w(relative(0.44))
            .min_w(px(200.))
            .max_w(px(360.))
            .flex_none()
            .bg(cx.theme().colors.list)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .h(px(40.))
                    .flex_none()
                    .px_1p5()
                    .gap_0p5()
                    // Equal shares fit all five labels at the smallest window size.
                    .children(Category::ALL.map(|category| {
                        let active = self.category == category;
                        Button::new(category.label())
                            .ghost()
                            .small()
                            .flex_1()
                            .min_w_0()
                            .px_0()
                            .label(category.label())
                            .toggled(active)
                            .text_color(cx.theme().muted_foreground)
                            .when(active, |button| {
                                button
                                    .bg(cx.theme().background)
                                    .text_color(cx.theme().foreground)
                                    .font_semibold()
                                    .shadow_sm()
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.category = category;
                                this.selected = None;
                                this.refilter(false, window, cx);
                                this.focus_search(window, cx);
                            }))
                    })),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .id("list")
                            .role(Role::ListBox)
                            .size_full()
                            .px_1p5()
                            .pb_1()
                            .overflow_y_scroll()
                            .track_scroll(&self.list)
                            .children(
                                self.rows
                                    .iter()
                                    .map(|e| self.row(e, current == Some(e.id), cx)),
                            ),
                    )
                    .vertical_scrollbar(&self.list),
            )
    }

    fn preview(&self, entry: &Arc<Entry>, cx: &mut Context<Self>) -> impl IntoElement {
        let id = entry.id;
        let (favorite, shared) = (entry.favorite, entry.shared);
        let has_text = entry.text.as_ref().is_some_and(|t| !t.trim().is_empty());
        let muted = cx.theme().muted_foreground;
        let bar = h_flex()
            .h(px(40.))
            .flex_none()
            .gap_1()
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .font_medium()
                    .child(kind_label(entry)),
            )
            .child(
                div()
                    .id("info")
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(muted)
                    .child(entry.info.clone()),
            )
            .when(self.data.mcp, |bar| {
                bar.child(
                    Button::new("share")
                        .ghost()
                        .small()
                        .icon(Icon::Share2)
                        .label(if shared { "已共享" } else { "共享" })
                        .map(|button| pressed(button, shared, cx))
                        .tooltip(if shared {
                            "撤销 MCP 共享"
                        } else if has_text {
                            "共享文字给 MCP"
                        } else {
                            "没有可共享的文字"
                        })
                        .disabled(!has_text)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if shared {
                                this.act(Action::Share(id, false), window, cx);
                            } else {
                                this.open(Page::Share(id), window, cx);
                            }
                        })),
                )
            })
            .when(has_text, |bar| {
                bar.child(
                    Button::new("translate")
                        .ghost()
                        .small()
                        .icon(Icon::Languages)
                        .tooltip("翻译文字")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.act(Action::Translate(id), window, cx);
                        })),
                )
            })
            .child(
                Button::new("favorite")
                    .ghost()
                    .small()
                    .icon(if favorite {
                        Glyph::new(Icon::StarFill).text_color(cx.theme().ring)
                    } else {
                        Glyph::new(Icon::Star)
                    })
                    .tooltip(if favorite { "取消收藏" } else { "收藏" })
                    .toggled(favorite)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.act(Action::Favorite(id, !favorite), window, cx);
                    })),
            )
            .child(
                Button::new("remove")
                    .ghost()
                    .small()
                    .icon(Icon::Trash)
                    .tooltip("移除这条记录")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.act(Action::Remove(id), window, cx);
                    })),
            );
        let view = v_flex()
            .id(("preview", id))
            .flex_1()
            .min_w_0()
            .h_full()
            .px_3()
            .pb_2p5()
            .child(bar);
        if entry.kind == "text" {
            let text = entry.text.as_deref().unwrap_or_default();
            let mut shown: String = text.chars().take(PREVIEW_LIMIT).collect();
            if shown.len() < text.len() {
                shown.push_str("\n… 仅预览前 12000 个字符，复制将保留全文。");
            }
            return view.child(
                div()
                    .id(("text", id))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .text_sm()
                    .line_height(relative(1.65))
                    .child(SelectableText::new(("body", id), shown)),
            );
        }
        let picture = self
            .preview
            .as_ref()
            .filter(|preview| preview.id == id)
            .and_then(|preview| preview.fitted.as_ref());
        let (measured, panel) = (self.picture.clone(), cx.entity());
        let recognized: SharedString = match entry.text.as_deref() {
            None => "正在本机识别…".into(),
            Some("") => "未识别到文字，请检查系统 OCR 语言包".into(),
            Some(text) => text.to_owned().into(),
        };
        view.child(
            div()
                .id("picture")
                .test_support()
                .relative()
                .flex_1()
                .min_h_0()
                .rounded(cx.theme().radius)
                .bg(cx.theme().muted)
                .overflow_hidden()
                .on_prepaint(move |bounds, window, _| {
                    if measured.replace(bounds).size != bounds.size {
                        // GPUI drops refresh requests made while it is drawing.
                        let panel = panel.clone();
                        window.on_next_frame(move |_, cx| panel.update(cx, |_, cx| cx.notify()));
                    }
                })
                .map(|frame| match (picture, self.thumbs.get(&id)) {
                    (Some((_, image)), _) => frame.child(
                        img(image.clone())
                            .absolute()
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    ),
                    // The thumbnail fills in until the preview is decoded.
                    (None, Some(thumb)) => frame.child(
                        img(thumb.clone())
                            .absolute()
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    ),
                    _ => frame,
                }),
        )
        .child(
            v_flex()
                .flex_none()
                .max_h(relative(0.42))
                .mt_2p5()
                .gap_1()
                .child(
                    h_flex()
                        .flex_none()
                        .gap_1()
                        .text_xs()
                        .text_color(muted)
                        .child(Glyph::new(Icon::ScanText).xsmall())
                        .child("图中文字"),
                )
                .child(
                    div()
                        .id(("ocr", id))
                        .min_h_0()
                        .overflow_y_scroll()
                        .line_height(relative(1.5))
                        .child(SelectableText::new(("recognized", id), recognized)),
                ),
        )
    }

    fn empty(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let blank = self.data.items.is_empty();
        let (title, text): (_, String) = match (blank, self.data.recording) {
            (true, true) => (
                "等待第一条记录",
                format!("在其他应用中复制图文，或按 {} 框选截图。", shortcut("A")),
            ),
            (true, false) => (
                "开启剪贴板历史",
                format!(
                    "{}\n复制密码等敏感内容前，请先暂停记录。",
                    if self.data.persistent {
                        "新复制的图文将保存在本机。"
                    } else {
                        "只记录新复制的图文，退出即清空。"
                    }
                ),
            ),
            (false, _) => (
                if self.searching(cx) {
                    "正在本机检索…"
                } else {
                    "没有匹配的记录"
                },
                "试试其他关键词或类型。".into(),
            ),
        };
        centered("empty")
            .child(
                h_flex()
                    .size_11()
                    .justify_center()
                    .rounded(cx.theme().radius_lg)
                    .bg(cx.theme().accent)
                    .text_color(cx.theme().accent_foreground)
                    .child(Glyph::new(Icon::ClipboardList).size_6()),
            )
            .child(heading(title))
            .child(paragraph(text, cx))
            .when(blank && !self.data.recording, |view| {
                view.child(
                    Button::new("start")
                        .primary()
                        .icon(Icon::Play)
                        .label("开启记录")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.act(Action::Toggle, window, cx);
                        })),
                )
            })
            .when(!blank, |view| {
                view.child(
                    Button::new("show-all")
                        .outline()
                        .label("查看全部")
                        .on_click(cx.listener(|this, _, window, cx| this.reset(window, cx))),
                )
            })
    }

    fn footer(&self, entry: Option<&Arc<Entry>>, cx: &mut Context<Self>) -> impl IntoElement {
        let recording = self.data.recording;
        let (shown, total) = (self.rows.len(), self.data.items.len());
        let count = if shown == total {
            format!("{total} 条")
        } else {
            format!("{shown} / {total} 条")
        };
        let bar = h_flex()
            .h(px(44.))
            .flex_none()
            .px_2p5()
            .gap_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("record")
                    .ghost()
                    .compact()
                    .icon(if recording { Icon::Pause } else { Icon::Play })
                    .text_color(cx.theme().accent_foreground)
                    .label(if recording {
                        "记录中"
                    } else {
                        "开启记录"
                    })
                    .accessibility_label(if recording {
                        "暂停记录"
                    } else {
                        "开启记录"
                    })
                    .tooltip(if recording {
                        "暂停记录"
                    } else {
                        "开启记录，暂停时截图仅复制"
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.act(Action::Toggle, window, cx);
                    })),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(count),
            )
            .child(div().flex_1());
        let Some(entry) = entry else { return bar };
        let id = entry.id;
        let picture = entry.kind != "text";
        let readable = entry.text.as_ref().is_some_and(|t| !t.is_empty());
        bar.when(picture, |bar| {
            bar.child(
                Button::new("edit")
                    .ghost()
                    .icon(Icon::Pencil)
                    .label("编辑")
                    .tooltip("编辑图片")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.act(Action::Edit(id), window, cx);
                    })),
            )
        })
        .when(picture && readable, |bar| {
            bar.child(
                Button::new("copy-text")
                    .ghost()
                    .label("复制文字")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.act(Action::CopyText(id), window, cx);
                    })),
            )
        })
        .child(
            Button::new("copy")
                .primary()
                .icon(Icon::Copy)
                .label(if picture {
                    "复制原图"
                } else {
                    "复制文字"
                })
                .child(hint("↵", cx))
                .tooltip(format!("回车复制，回到目标应用按 {} 粘贴", paste()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.act(Action::Copy(id), window, cx);
                })),
        )
    }

    fn history(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let entry = self.current();
        let blank = self.data.items.is_empty();
        v_flex()
            .flex_1()
            .min_h_0()
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .when(!blank, |view| {
                        view.child(self.sidebar(entry.as_ref().map(|e| e.id), cx))
                    })
                    .map(|view| match &entry {
                        Some(entry) => view.child(self.preview(entry, cx)),
                        None => view.child(self.empty(cx)),
                    }),
            )
            .when(!blank || self.data.recording, |view| {
                view.child(self.footer(entry.as_ref(), cx))
            })
    }

    fn cancel_button(&self, cx: &mut Context<Self>) -> Button {
        let back = self.page.back();
        Button::new("cancel")
            .outline()
            .label("取消")
            .on_click(cx.listener(move |this, _, window, cx| this.open(back, window, cx)))
    }

    fn clear_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        centered("clear")
            .child(heading(format!(
                "清空全部 {} 条历史？",
                self.data.items.len()
            )))
            .child(paragraph(
                "包含收藏及共享记录。无法撤销，系统剪贴板中的内容会保留。",
                cx,
            ))
            .child(
                h_flex().gap_2().child(self.cancel_button(cx)).child(
                    Button::new("confirm")
                        .danger()
                        .label("确认清空")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.act(Action::Clear, window, cx);
                        })),
                ),
            )
    }

    fn storage_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self.data.persistent;
        let confirm = Button::new("confirm").on_click(cx.listener(move |this, _, window, cx| {
            this.act(Action::Persist(!on), window, cx);
        }));
        let (title, text, confirm) = if on {
            (
                "关闭保存并移除本地副本？",
                "删除已保存的图文、收藏和向量，撤销所有 MCP 授权。当前历史仍在内存中，退出后清空。",
                confirm.danger().label("关闭并删除副本"),
            )
        } else {
            (
                "将历史保存在这台电脑？",
                "当前和今后的记录（含原图及识别结果）会写入未加密的 SQLite 数据库。请先移除敏感内容。MCP 默认关闭。",
                confirm.primary().label("确认保存"),
            )
        };
        centered("storage")
            .child(heading(title))
            .child(paragraph(text, cx))
            .child(
                h_flex()
                    .gap_2()
                    .child(self.cancel_button(cx))
                    .child(confirm),
            )
    }

    fn share_page(&self, id: u64, cx: &mut Context<Self>) -> impl IntoElement {
        let entry = self.data.items.iter().find(|e| e.id == id);
        let text = entry.and_then(|e| e.text.clone()).filter(|t| !t.is_empty());
        let what = if entry.is_some_and(|e| e.kind == "text") {
            "文字"
        } else {
            "识别结果"
        };
        let missing = text.is_none();
        centered("grant")
            .child(heading(format!("允许 MCP 读取以下{what}？")))
            .child(paragraph(
                "任何已连接的客户端都能读取全文，可能转发给云端模型。不会提供原图。",
                cx,
            ))
            .child(
                div()
                    .id("shared-text")
                    .w_full()
                    .min_h(px(30.))
                    .flex_shrink(1.)
                    .overflow_y_scroll()
                    .p_2()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().muted)
                    .text_sm()
                    .child(SelectableText::new(
                        "grant-text",
                        text.unwrap_or_else(|| "此记录已移除".into()),
                    )),
            )
            .child(
                h_flex().gap_2().child(self.cancel_button(cx)).child(
                    Button::new("confirm")
                        .primary()
                        .label("确认共享文字")
                        .disabled(missing)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.act(Action::Share(id, true), window, cx);
                        })),
                ),
            )
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fit_picture(window);
        let view = v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_size(px(13.));
        if let Some(editor) = &self.editor {
            return view.child(editor.clone());
        }
        view.key_context("Panel")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_cancel))
            .on_action(cx.listener(Self::on_confirm))
            .on_action(cx.listener(|this, _: &Previous, window, cx| this.step(-1, window, cx)))
            .on_action(cx.listener(|this, _: &Next, window, cx| this.step(1, window, cx)))
            .child(self.header(cx))
            .children(self.alert(cx))
            .children(self.saved(cx))
            .child(match self.page {
                Page::List => self.history(cx).into_any_element(),
                Page::Settings => self.settings_page(cx).into_any_element(),
                Page::Clear => self.clear_page(cx).into_any_element(),
                Page::Storage => self.storage_page(cx).into_any_element(),
                Page::Translate => self.translate_page(cx).into_any_element(),
                Page::Share(id) => self.share_page(id, cx).into_any_element(),
            })
    }
}

/// A message across the top of the panel.
pub(super) fn notice(message: impl Into<SharedString>, _: &App) -> Alert {
    Alert::warning("notice", message.into())
        .banner()
        .small()
        .flex_none()
}

/// Marks the active choice of a toggle button.
pub(super) fn pressed(button: Button, active: bool, cx: &App) -> Button {
    button.toggled(active).when(active, |button| {
        button
            .selected(true)
            .bg(cx.theme().accent)
            .text_color(cx.theme().accent_foreground)
    })
}

/// A shortcut shown inside a button.
pub(super) fn hint(keys: &str, _: &App) -> impl IntoElement {
    div().text_xs().opacity(0.75).child(keys.to_owned())
}

/// The global shortcut ending in `key`, as each platform writes it.
pub(super) fn shortcut(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌃⌥{key}")
    } else {
        format!("Ctrl+Alt+{key}")
    }
}

pub(super) fn paste() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘V"
    } else {
        "Ctrl+V"
    }
}

fn clock(time: u64) -> String {
    use chrono::{Local, TimeZone as _};
    Local
        .timestamp_millis_opt(time as i64)
        .single()
        .map(|t| t.format("%H:%M").to_string())
        .unwrap_or_default()
}

fn centered(id: &'static str) -> Stateful<Div> {
    v_flex()
        .id(id)
        .flex_1()
        .h_full()
        .min_h_0()
        .p_3p5()
        .gap_2()
        .items_center()
        .justify_center()
        .overflow_y_scroll()
}

fn heading(text: impl Into<SharedString>) -> impl IntoElement {
    div().text_base().font_semibold().child(text.into())
}

fn paragraph(text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    div()
        .max_w_full()
        .px_3()
        .pb_2()
        .text_center()
        .line_height(relative(1.6))
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}
