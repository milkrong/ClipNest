//! rust-glass frontend. The GPUI host owns the only Core; anonymous pipes carry
//! bounded render snapshots and typed commands, never a second database owner.
use crate::state::{Action as CoreAction, Event, Shared};
use rust_glass::{input::Key, prelude::*};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::{BufRead, Write},
    process::{Child, ChildStdin, Stdio},
    sync::{Arc, Mutex},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    Action(CoreAction),
    Settings,
    ResetDemo,
    CopyRange { id: u64, start: usize, end: usize },
    Share(u64),
    Focus(bool),
    Capture,
    Translate,
    Cast,
    Hide,
    Legacy,
    RendererExited,
    Quit,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Row {
    id: u64,
    favorite: bool,
    shared: bool,
    kind: String,
    info: String,
    time: u64,
    text: Arc<String>,
    png: Option<Arc<Vec<u8>>>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Data {
    rows: Vec<Row>,
    recording: bool,
    mcp: bool,
    demo: bool,
    notice: String,
    edit_after_capture: bool,
    remember: bool,
}

impl Data {
    fn from_core(core: &Shared, previews: &mut HashMap<u64, Option<Arc<Vec<u8>>>>) -> Self {
        let data = core.snapshot();
        previews.retain(|id, _| data.items.iter().any(|entry| entry.id == *id));
        Self {
            rows: data
                .items
                .iter()
                .map(|e| Row {
                    id: e.id,
                    favorite: e.favorite,
                    shared: e.shared,
                    kind: e.kind.into(),
                    info: e.info.clone(),
                    time: e.time,
                    // Only rendering is bounded. Copy still uses the original Core payload.
                    text: Arc::new(e.text.clone().unwrap_or_default()),
                    png: previews
                        .entry(e.id)
                        .or_insert_with(|| match e.content.as_ref() {
                            clipnest::history::Content::Png(png) => {
                                clipnest::history::thumbnail(png, 960)
                                    .and_then(|im| clipnest::history::encode(&im).ok())
                                    .map(Arc::new)
                            }
                            _ => None,
                        })
                        .clone(),
                })
                .collect(),
            recording: data.recording,
            mcp: data.mcp,
            demo: data.demo,
            edit_after_capture: data.edit_after_capture,
            remember: data.remember,
            notice: [data.notice, data.conflict]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("  "),
        }
    }
}

#[derive(Serialize, Deserialize)]
enum Message {
    Data(Data),
    Visible(bool),
}

pub struct Bridge {
    child: Child,
    input: ChildStdin,
    pub focused: bool,
    previews: HashMap<u64, Option<Arc<Vec<u8>>>>,
}

impl Bridge {
    pub fn spawn(
        events: futures_channel::mpsc::UnboundedSender<Event>,
        demo: bool,
    ) -> Result<Self, String> {
        let mut command =
            std::process::Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
        command
            .arg("--glass-view")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if demo {
            command.arg("--demo");
        }
        if demo && std::env::args().any(|a| a == "--glass-smoke") {
            command.arg("--glass-smoke");
        }
        if demo {
            let args: Vec<_> = std::env::args().collect();
            if let Some(path) = args
                .iter()
                .position(|a| a == "--glass-check")
                .and_then(|i| args.get(i + 1))
            {
                command.arg("--glass-check").arg(path);
            }
        }
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        let input = child.stdin.take().ok_or("missing frontend pipe")?;
        let output = child.stdout.take().ok_or("missing command pipe")?;
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(output)
                .lines()
                .map_while(Result::ok)
            {
                if let Ok(command) = serde_json::from_str::<Command>(&line) {
                    let _ = events.unbounded_send(Event::Glass(command));
                }
            }
            // A crashed renderer must leave a usable native route.
            let _ = events.unbounded_send(Event::Glass(Command::RendererExited));
        });
        Ok(Self {
            child,
            input,
            focused: false,
            previews: HashMap::new(),
        })
    }

    fn send(&mut self, message: Message) {
        if let Ok(json) = serde_json::to_vec(&message) {
            let _ = self.input.write_all(&json);
            let _ = self.input.write_all(b"\n");
            let _ = self.input.flush();
        }
    }
    pub fn sync(&mut self, core: &Shared) {
        let data = Data::from_core(core, &mut self.previews);
        self.send(Message::Data(data));
    }
    pub fn visibility(&mut self, show: bool) {
        self.send(Message::Visible(show));
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct Inbox {
    messages: Vec<Message>,
    waker: Option<rust_glass::Waker>,
}

struct FilterCache {
    query: String,
    category: usize,
    rows: Vec<Row>,
}

struct Frontend {
    data: Data,
    inbox: Arc<Mutex<Inbox>>,
    query: String,
    category: usize,
    selected: Option<u64>,
    dark: bool,
    backdrop_alt: bool,
    backdrops: HashMap<(bool, bool), ImageId>,
    detail: bool,
    images: HashMap<u64, (ImageId, Vec2)>,
    feedback: String,
    capture: bool,
    sent: Vec<Command>,
    focused: bool,
    keyboard_scroll: Option<usize>,
    thumbs: HashMap<u64, (ImageId, Vec2)>,
    delete: Option<u64>,
    delete_focus: bool,
    delete_action_id: Option<Id>,
    zoom: bool,
    text_selection: Option<(u64, usize, usize)>,
    uploads: usize,
    smoke_deadline: Option<std::time::Instant>,
    menu_ids: Vec<Id>,
    control_ids: Vec<Id>,
    filter_cache: std::cell::RefCell<Option<FilterCache>>,
    last_feedback: String,
    text_page: usize,
    text_reset: bool,
    keyboard_selection: bool,
    preview_core: Option<Shared>,
    preview_images: HashMap<u64, Option<Arc<Vec<u8>>>>,
    exit_requested: bool,
    presentation_check: Option<std::path::PathBuf>,
    #[cfg(target_os = "macos")]
    preview_activation_requested: bool,
}

impl Frontend {
    fn new(data: Data, capture: bool) -> Self {
        Self {
            data,
            inbox: Arc::default(),
            query: String::new(),
            category: 0,
            selected: None,
            dark: false,
            backdrop_alt: false,
            backdrops: HashMap::new(),
            detail: false,
            images: HashMap::new(),
            feedback: String::new(),
            capture,
            sent: Vec::new(),
            focused: false,
            keyboard_scroll: None,
            thumbs: HashMap::new(),
            delete: None,
            delete_focus: false,
            delete_action_id: None,
            zoom: false,
            text_selection: None,
            uploads: 0,
            smoke_deadline: None,
            menu_ids: Vec::new(),
            control_ids: Vec::new(),
            filter_cache: std::cell::RefCell::new(None),
            last_feedback: String::new(),
            text_page: 0,
            text_reset: false,
            keyboard_selection: false,
            preview_core: None,
            preview_images: HashMap::new(),
            exit_requested: false,
            presentation_check: None,
            #[cfg(target_os = "macos")]
            preview_activation_requested: false,
        }
    }
    fn send(&mut self, command: Command) {
        if self.data.demo {
            if matches!(command, Command::Capture) {
                let id = self
                    .data
                    .rows
                    .iter()
                    .find(|r| r.kind == "shot")
                    .map(|r| r.id);
                self.select(id);
                self.detail = true;
                self.feedback = "演示截图样例 · 未读取屏幕".into();
                return;
            }
            if matches!(
                command,
                Command::Translate
                    | Command::Cast
                    | Command::Settings
                    | Command::Legacy
                    | Command::Action(CoreAction::Translate(_) | CoreAction::Edit(_))
            ) {
                self.feedback = "隔离演示不启动系统工具或网络；正式模式可用。".into();
                return;
            }
        }
        if self.capture {
            self.sent.push(command);
            return;
        }
        if let Some(core) = self.preview_core.clone() {
            let result = match command {
                Command::Action(
                    action @ (CoreAction::Favorite(..)
                    | CoreAction::Remove(_)
                    | CoreAction::Copy(_)
                    | CoreAction::CopyText(_)
                    | CoreAction::Remember(_)
                    | CoreAction::EditAfterCapture(_)),
                ) => core.perform(action),
                Command::CopyRange { id, start, end } => copy_range(&core, id, start, end),
                Command::ResetDemo => demo_model().map(|model| {
                    *core.lock() = model;
                }),
                Command::Quit | Command::Hide => {
                    self.exit_requested = true;
                    Ok(())
                }
                Command::Focus(_) => Ok(()),
                _ => Err("隔离演示不提供此系统操作".into()),
            };
            if let Err(error) = result {
                self.feedback = error;
            }
            self.data = Data::from_core(&core, &mut self.preview_images);
            self.filter_cache.borrow_mut().take();
            return;
        }
        if let Ok(json) = serde_json::to_string(&command) {
            println!("{json}");
        }
    }
    fn action(&mut self, action: CoreAction) {
        if self.data.demo && matches!(action, CoreAction::Edit(_) | CoreAction::Translate(_)) {
            self.send(Command::Action(action));
            return;
        }
        self.send(Command::Action(action));
        self.feedback = if matches!(action, CoreAction::Copy(_) | CoreAction::CopyText(_)) {
            if self.data.demo {
                "演示复制请求 · 未写入系统剪贴板"
            } else {
                "已请求复制 · 可返回目标应用粘贴"
            }
        } else {
            if self.data.demo {
                "演示状态已提交 · 仅虚构数据"
            } else {
                "操作已提交"
            }
        }
        .into();
    }
    fn rows(&self) -> Vec<Row> {
        let query = self.query.trim().to_lowercase();
        if let Some(cache) = self.filter_cache.borrow().as_ref() {
            if cache.query == query && cache.category == self.category {
                return cache.rows.clone();
            }
        }
        let rows: Vec<_> = self
            .data
            .rows
            .iter()
            .filter(|r| {
                (match self.category {
                    1 => r.kind == "text",
                    2 => r.kind != "text",
                    3 => r.kind == "shot",
                    4 => r.favorite,
                    _ => true,
                }) && (query.is_empty()
                    || r.text.to_lowercase().contains(&query)
                    || r.info.to_lowercase().contains(&query))
            })
            .cloned()
            .collect();
        *self.filter_cache.borrow_mut() = Some(FilterCache {
            query,
            category: self.category,
            rows: rows.clone(),
        });
        rows
    }
    fn ink(&self) -> Color {
        Color::hex(if self.dark { 0xe9f1ee } else { 0x203b34 })
    }
    fn muted(&self) -> Color {
        Color::hex(if self.dark { 0xaac0b6 } else { 0x526a60 })
    }
    fn accent(&self) -> Color {
        Color::hex(if self.dark { 0xa2e6c5 } else { 0x14583f })
    }
    fn load_images(&mut self, ctx: &mut Context) {
        self.images.retain(|id, (image, _)| {
            let keep = self.selected == Some(*id) && self.data.rows.iter().any(|r| r.id == *id);
            if !keep {
                ctx.remove_image(*image);
            }
            keep
        });
        self.thumbs.retain(|id, (image, _)| {
            let keep = self.data.rows.iter().any(|r| r.id == *id);
            if !keep {
                ctx.remove_image(*image);
            }
            keep
        });
    }
    fn image_for(
        &mut self,
        ctx: &mut Context,
        row: &Row,
        thumbnail: bool,
    ) -> Option<(ImageId, Vec2)> {
        let cache = if thumbnail {
            &mut self.thumbs
        } else {
            &mut self.images
        };
        if let Some(image) = cache.get(&row.id) {
            return Some(*image);
        }
        let png = row.png.as_ref()?;
        let image = clipnest::history::decode(png)?;
        let image = if thumbnail {
            image.thumbnail(128, 128)
        } else {
            image
        };
        let rgba = image.to_rgba8();
        let size = vec2(rgba.width() as f32, rgba.height() as f32);
        let image = (
            ctx.add_image(rgba.width(), rgba.height(), rgba.into_raw()),
            size,
        );
        cache.insert(row.id, image);
        self.uploads += 1;
        Some(image)
    }
    fn select(&mut self, id: Option<u64>) {
        if self.selected != id {
            self.zoom = false;
            self.text_selection = None;
            self.text_page = 0;
            self.text_reset = true;
        }
        self.selected = id;
    }
    fn reconcile(&mut self, rows: &[Row]) {
        if !rows.iter().any(|r| Some(r.id) == self.selected) {
            self.select(rows.first().map(|r| r.id));
        }
    }
    fn request_delete(&mut self, id: u64) {
        self.delete = Some(id);
        self.delete_focus = true;
        self.delete_action_id = None;
    }
    fn confirm_delete(&mut self, id: u64) {
        let rows = self.rows();
        let at = rows.iter().position(|r| r.id == id).unwrap_or(0);
        self.select(
            rows.get(at + 1)
                .or_else(|| at.checked_sub(1).and_then(|i| rows.get(i)))
                .map(|r| r.id),
        );
        self.action(CoreAction::Remove(id));
    }
    fn search_tools(&mut self, ui: &mut Ui, narrow: bool, w: f32, focus_search: bool) {
        let response = ui.add(
            TextEdit::new(&mut self.query)
                .search()
                .hint("")
                .width(w - if narrow { 262.0 } else { 420.0 }),
        );
        if let Some(node) = ui.access(
            response.id,
            rust_glass::accessibility::Role::SearchInput,
            response.rect,
        ) {
            node.label("搜索内容或 OCR");
        }
        if self.query.is_empty() {
            let hint = ui.layout_text(
                if narrow {
                    "搜索内容或 OCR"
                } else {
                    "搜索文字、链接或截图中的字 · ⌘F"
                },
                &TextStyle::new(13.0).truncate(response.rect.width() - 50.0),
            );
            ui.painter().text(
                vec2(
                    response.rect.min.x + 36.0,
                    response.rect.center().y - hint.size.y * 0.5,
                ),
                &hint,
                self.muted(),
            );
        }
        if focus_search {
            ui.ctx.set_focus(Some(response.id));
            ui.ctx.request_repaint();
        }
        if response.changed() {
            self.select(None);
            self.detail = false;
            self.keyboard_scroll = Some(0);
        }
        let shot = ui.add(Button::new("").icon(Icon::Camera).plain());
        tip(
            ui,
            &shot,
            if self.data.demo {
                "查看截图样例 · 不读取屏幕"
            } else {
                "截图 · Control+Alt+A"
            },
        );
        if shot.clicked {
            self.send(Command::Capture);
        }
        let recording = ui.add(
            Button::new(if narrow { "录屏" } else { "" })
                .icon(Icon::Window)
                .plain(),
        );
        tip(
            ui,
            &recording,
            if self.data.demo {
                "录屏（正式模式）"
            } else {
                "录屏 · Control+Alt+R"
            },
        );
        if recording.clicked {
            self.send(Command::Cast);
        }
        let translate = ui.add(
            Button::new(if narrow { "译屏" } else { "" })
                .icon(Icon::Layers)
                .plain(),
        );
        tip(
            ui,
            &translate,
            if self.data.demo {
                "译屏（正式模式）"
            } else {
                "译屏 · Control+Alt+F"
            },
        );
        if translate.clicked {
            self.send(Command::Translate);
        }
    }
    fn draw_row(&mut self, ui: &mut Ui, row: &Row) {
        let area = ui.allocate(vec2(ui.available_width() - 8.0, 66.0));
        let selected = self.selected == Some(row.id);
        if selected {
            let mut material = optical_material(false);
            material.tint = Some(self.accent().fade(if self.dark { 0.12 } else { 0.06 }));
            ui.glass(
                ui.make_id(("selected", row.id)),
                area,
                11.0,
                material,
                false,
            );
            ui.painter().fill(
                rect(area.min.x, area.min.y + 15.0, 3.0, 36.0),
                2.0,
                self.accent(),
            );
        }
        let response = ui.interact(ui.make_id(row.id), area, Sense::Click);
        ui.focusable(response.id);
        ui.focus_ring(response.id, area, 8.0);
        if selected && self.keyboard_selection {
            ui.painter()
                .stroke(area.shrink(1.0), 7.0, 1.1, self.accent());
        }
        if let Some(node) = ui.access(response.id, rust_glass::accessibility::Role::ListItem, area)
        {
            node.label(format!(
                "{} {} {}",
                row.kind_label(),
                row.title(),
                row.time_label()
            ));
        }
        let media = rect(area.min.x + 10.0, area.min.y + 11.0, 50.0, 44.0);
        if let Some((id, size)) = self.image_for(ui.ctx, row, true) {
            let fitted = fit_rect(media, size);
            ui.painter().fill(
                media,
                5.0,
                Color::hex(if self.dark { 0x1d3028 } else { 0xe9eee9 }),
            );
            ui.painter()
                .image(fitted, 3.0, id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
        } else {
            ui.painter().fill(media, 6.0, self.muted().fade(0.10));
            if row.kind == "text" && !row.is_link() {
                let c = media.center();
                let color = self.muted();
                ui.painter()
                    .line(c + vec2(-7.0, -7.0), c + vec2(7.0, -7.0), 1.65, color);
                ui.painter()
                    .line(c + vec2(0.0, -7.0), c + vec2(0.0, 7.0), 1.65, color);
                ui.painter()
                    .line(c + vec2(-3.0, 7.0), c + vec2(3.0, 7.0), 1.65, color);
            } else {
                ui.painter()
                    .icon(media.center(), 24.0, row.icon(), self.muted());
            }
        }
        let x = area.min.x + 72.0;
        let right = area.max.x - 12.0;
        let time = ui.layout_text(&row.time_label(), &TextStyle::new(11.0));
        let time_x = right - time.size.x;
        ui.painter()
            .text(vec2(time_x, area.min.y + 14.0), &time, self.muted());
        let title = ui.layout_text(
            row.title(),
            &TextStyle::new(13.0)
                .weight(Weight::Medium)
                .truncate((time_x - x - 12.0).max(20.0)),
        );
        ui.painter()
            .text(vec2(x, area.min.y + 12.0), &title, self.ink());
        let meta = ui.layout_text(
            &format!("{} · {}", row.kind_label(), row.info),
            &TextStyle::new(11.0).truncate((right - x - 24.0).max(20.0)),
        );
        ui.painter()
            .text(vec2(x, area.min.y + 37.0), &meta, self.muted());
        if row.favorite {
            ui.painter().icon(
                vec2(right - 6.0, area.min.y + 45.0),
                13.0,
                Icon::Star,
                self.accent(),
            );
        }
        if response.double_clicked
            || (response.focused && response.clicked && ui.ctx.input.key(Key::Enter))
        {
            self.action(CoreAction::Copy(row.id));
        }
        if response.clicked {
            self.keyboard_selection = false;
            self.select(Some(row.id));
            self.detail = true;
        }
    }
    fn selectable_text(&mut self, ui: &mut Ui, row: &Row, text: &str, size: f32, base: usize) {
        let layout = ui.layout_text(text, &TextStyle::new(size).wrap(ui.available_width()));
        let area = ui.allocate(layout.size);
        let response = ui.interact(ui.make_id((row.id, "selection", base)), area, Sense::Drag);
        if response.hovered || response.held {
            ui.ctx.cursor = rust_glass::context::Cursor::Text;
        }
        if let Some(node) = ui.access(response.id, rust_glass::accessibility::Role::Label, area) {
            node.label("可选择的文字").value(text);
        }
        if response.pressed {
            if let Some(p) = response.pointer {
                let at = layout.hit(p - area.min);
                self.text_selection = Some((row.id, base + at, base + at));
            }
        }
        if response.held {
            if let (Some(p), Some((id, start, _))) = (response.pointer, self.text_selection) {
                if id == row.id {
                    self.text_selection = Some((id, start, base + layout.hit(p - area.min)));
                }
            }
        }
        if let Some((id, a, b)) = self.text_selection {
            if id == row.id && a != b {
                let start = a.min(b).saturating_sub(base);
                let end = a.max(b).saturating_sub(base);
                let mut line: Option<(f32, f32, f32, f32)> = None;
                for (i, ch) in text.char_indices().filter(|(i, _)| *i >= start && *i < end) {
                    let (x, y, h) = layout.caret(i);
                    let (nx, ny, _) = layout.caret(i + ch.len_utf8());
                    let end_x = if ny == y { nx } else { layout.size.x };
                    match line {
                        Some((lx, ly, _, lh)) if ly == y => line = Some((lx, ly, end_x, lh)),
                        old => {
                            if let Some((lx, ly, rx, lh)) = old {
                                ui.painter().fill(
                                    rect(area.min.x + lx, area.min.y + ly, rx - lx, lh),
                                    1.0,
                                    self.accent().fade(0.22),
                                );
                            }
                            line = Some((x, y, end_x, h));
                        }
                    }
                }
                if let Some((x, y, rx, h)) = line {
                    ui.painter().fill(
                        rect(area.min.x + x, area.min.y + y, rx - x, h),
                        1.0,
                        self.accent().fade(0.22),
                    );
                }
            }
        }
        ui.painter().text(area.min, &layout, self.ink());
    }
    fn copy_selection(&mut self) {
        if let Some((id, a, b)) = self.text_selection.filter(|(_, a, b)| a != b) {
            self.send(Command::CopyRange {
                id,
                start: a.min(b),
                end: a.max(b),
            });
            self.feedback = if self.data.demo {
                "演示选区复制请求 · 未写入系统剪贴板"
            } else {
                "已请求复制所选文字"
            }
            .into();
        }
    }
    fn preview(&mut self, ui: &mut Ui, row: &Row, height: f32) {
        let ink = self.ink();
        let muted = self.muted();
        ui.styled_text(
            row.title(),
            TextStyle::new(15.0)
                .weight(Weight::Semibold)
                .truncate(ui.available_width()),
            ink,
        );
        ui.styled_text(
            &format!("{}   {}   {}", row.kind_label(), row.time_label(), row.info),
            TextStyle::new(11.0),
            muted,
        );
        ui.space(3.0);
        let mut menu_action = None;
        let toolbar = rect(
            ui.next_pos().x - 4.0,
            ui.next_pos().y - 3.0,
            if row.png.is_some() { 312.0 } else { 245.0 },
            34.0,
        );
        let surface = ui.glass(
            ui.make_id("floating-tools"),
            toolbar,
            8.0,
            ui.ctx.theme.regular,
            false,
        );
        let old_surface = ui.surface;
        ui.surface = surface;
        ui.horizontal(|ui| {
            let primary = copy_button(
                ui,
                if row.png.is_some() {
                    "复制原图"
                } else {
                    "复制文字"
                },
                self.dark,
            );
            tip(ui, &primary, "复制原内容 · Enter");
            if primary.clicked {
                self.action(CoreAction::Copy(row.id));
            }
            let previous_accent = ui.ctx.theme.accent;
            ui.ctx.theme.accent = if row.favorite {
                self.accent()
            } else {
                self.muted().fade(0.65)
            };
            let favorite = ui.add(
                Button::icon_only(Icon::Star)
                    .plain()
                    .selected(row.favorite)
                    .corner(6.0),
            );
            ui.ctx.theme.accent = previous_accent;
            tip(
                ui,
                &favorite,
                if row.favorite {
                    platform_key("取消收藏 · ⌘D", "取消收藏 · Ctrl+D")
                } else {
                    platform_key("收藏 · ⌘D", "收藏 · Ctrl+D")
                },
            );
            if favorite.clicked {
                self.action(CoreAction::Favorite(row.id, !row.favorite));
            }
            if row.png.is_some() {
                let edit = ui.add(Button::icon_only(Icon::Pencil).plain().corner(6.0));
                tip(
                    ui,
                    &edit,
                    if self.data.demo {
                        platform_key("标注裁剪（正式版） · ⌘E", "标注裁剪（正式版） · Ctrl+E")
                    } else {
                        platform_key("标注与裁剪 · ⌘E", "标注与裁剪 · Ctrl+E")
                    },
                );
                if edit.clicked {
                    self.action(CoreAction::Edit(row.id));
                }
                let zoom = ui.add(
                    Button::icon_only(Icon::Search)
                        .plain()
                        .selected(self.zoom)
                        .corner(6.0),
                );
                tip(ui, &zoom, "切换适合窗口 / 放大滚动");
                if zoom.clicked {
                    self.zoom = !self.zoom;
                }
            }
            let more = MenuButton::new("更多")
                .icon(Icon::Ellipsis)
                .menu_width(258.0)
                .show(ui, |ui| {
                    if row.png.is_some()
                        && ui
                            .add(
                                MenuItem::new("复制识别文字")
                                    .icon(Icon::Copy)
                                    .shortcut(platform_key("⇧↵", "Shift+Enter")),
                            )
                            .clicked
                    {
                        menu_action = Some(0);
                    }
                    if ui
                        .add(
                            MenuItem::new(if self.data.demo {
                                "翻译（正式版）"
                            } else {
                                "翻译此内容"
                            })
                            .icon(Icon::Layers)
                            .shortcut(platform_key("⌘T", "Ctrl+T")),
                        )
                        .clicked
                    {
                        menu_action = Some(1);
                    }
                    if self
                        .text_selection
                        .is_some_and(|(id, a, b)| id == row.id && a != b)
                        && ui
                            .add(
                                MenuItem::new("复制所选文字")
                                    .icon(Icon::Copy)
                                    .shortcut(platform_key("⌘C", "Ctrl+C")),
                            )
                            .clicked
                    {
                        menu_action = Some(2);
                    }
                    if self.data.mcp
                        && ui
                            .add(
                                MenuItem::new(if row.shared {
                                    "撤销 MCP 共享"
                                } else {
                                    "MCP 共享授权…"
                                })
                                .icon(Icon::Share),
                            )
                            .clicked
                    {
                        menu_action = Some(3);
                    }
                    ui.separator();
                    if ui
                        .add(
                            MenuItem::new("删除这条记录…")
                                .icon(Icon::Trash)
                                .destructive()
                                .text_color(Color::hex(if self.dark {
                                    0xffc1b5
                                } else {
                                    0xa62b25
                                })),
                        )
                        .clicked
                    {
                        menu_action = Some(4);
                    }
                });
            self.menu_ids.push(more.id);
            if menu_action.is_some() {
                ui.ctx.set_popup(more.id, false);
            }
        });
        ui.surface = old_surface;
        match menu_action {
            Some(0) => self.action(CoreAction::CopyText(row.id)),
            Some(1) => self.action(CoreAction::Translate(row.id)),
            Some(2) => self.copy_selection(),
            Some(3) if row.shared => self.action(CoreAction::Share(row.id, false)),
            Some(3) => self.send(Command::Share(row.id)),
            Some(4) => self.request_delete(row.id),
            _ => {}
        }
        ui.space(5.0);
        let content_h = (height - 91.0).max(80.0);
        if let Some((id, size)) = self.image_for(ui.ctx, row, false) {
            if self.zoom {
                ScrollArea::both()
                    .id("image-zoom")
                    .height(content_h)
                    .content_width(size.x * 2.0)
                    .show(ui, |ui| {
                        ui.image(id, size * 2.0, 4.0);
                    });
            } else {
                let ocr_heading = "识别文字 · 可拖选，滚动查看更多";
                let header_h = ui.layout_text(ocr_heading, &TextStyle::new(10.0)).size.y;
                let line_h = ui.layout_text("识别文字", &TextStyle::new(12.0)).caret(0).2;
                let summary_h = if row.text.is_empty() {
                    0.0
                } else {
                    header_h + ui.spacing + line_h * if height < 400.0 { 2.0 } else { 3.0 }
                };
                let box_rect = ui.allocate(vec2(
                    ui.available_width(),
                    (content_h - summary_h - 8.0).max(60.0),
                ));
                ui.glass(
                    ui.make_id("image-bearing"),
                    box_rect,
                    12.0,
                    optical_material(false),
                    false,
                );
                ui.painter().image(
                    fit_rect(box_rect.shrink(4.0), size),
                    3.0,
                    id,
                    rect(0.0, 0.0, 1.0, 1.0),
                    Color::WHITE,
                );
                if !row.text.is_empty() {
                    ui.space(5.0);
                    ScrollArea::new()
                        .id("ocr-summary")
                        .height(summary_h)
                        .show(ui, |ui| {
                            ui.styled_text(ocr_heading, TextStyle::new(10.0), self.muted());
                            let text: String = row.text.chars().take(12_000).collect();
                            self.selectable_text(ui, row, &text, 12.0, 0);
                        });
                }
            }
        } else {
            let pages = row.text.chars().count().div_ceil(12_000).max(1);
            self.text_page = self.text_page.min(pages - 1);
            if self.text_reset {
                rust_glass::widgets::scroll::set_scroll_offset(ui, "detail-text", Vec2::ZERO);
                self.text_reset = false;
            }
            let base = row
                .text
                .char_indices()
                .nth(self.text_page * 12_000)
                .map(|(i, _)| i)
                .unwrap_or(0);
            let end = row.text[base..]
                .char_indices()
                .nth(12_000)
                .map(|(i, _)| base + i)
                .unwrap_or(row.text.len());
            ScrollArea::new()
                .id("detail-text")
                .height(content_h - if pages > 1 { 33.0 } else { 0.0 })
                .show(ui, |ui| {
                    self.selectable_text(ui, row, &row.text[base..end], 14.0, base);
                });
            if pages > 1 {
                ui.horizontal(|ui| {
                    if self.text_page > 0 && ui.button("上一段").clicked {
                        self.text_page -= 1;
                        self.text_selection = None;
                        self.text_reset = true;
                    }
                    ui.styled_text(
                        &format!("第 {} / {} 段 · 复制保留全文", self.text_page + 1, pages),
                        TextStyle::new(10.0),
                        self.muted(),
                    );
                    if self.text_page + 1 < pages && ui.button("下一段").clicked {
                        self.text_page += 1;
                        self.text_selection = None;
                        self.text_reset = true;
                    }
                });
            }
        }
    }
}

impl Row {
    fn title(&self) -> &str {
        self.text
            .lines()
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("未识别文字的图片")
    }
    fn is_link(&self) -> bool {
        self.text.starts_with("https://") || self.text.starts_with("http://")
    }
    fn kind_label(&self) -> &str {
        if self.is_link() {
            "链接"
        } else {
            match self.kind.as_str() {
                "shot" => "截图",
                "text" => "文字",
                _ => "图片",
            }
        }
    }
    fn icon(&self) -> Icon {
        if self.is_link() {
            Icon::Link
        } else if self.png.is_some() {
            Icon::Photo
        } else {
            Icon::Keyboard
        }
    }
    fn time_label(&self) -> String {
        chrono::DateTime::from_timestamp((self.time / 1000) as i64, 0)
            .map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string())
            .unwrap_or_else(|| "--:--".into())
    }
}

// The GPU refracts this continuous field at each curved glass boundary. A
// deterministic analytic image gives both native and Headless the same optics.
fn optical_backdrop(dark: bool, alternate: bool) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(960 * 640 * 4);
    for y in 0..640 {
        for x in 0..960 {
            let u = x as f32 / 960.0;
            let v = y as f32 / 640.0;
            let shift = if alternate { 0.24 } else { 0.0 };
            let d = v - (0.27 + 0.46 * (u - 0.20 + shift).powi(2));
            let ribbon = (-((d + 0.035) / 0.075).powi(2)).exp();
            let ridge = (-((d - 0.075) / 0.025).powi(2)).exp();
            let soft = (-((d - 0.17) / 0.19).powi(2)).exp();
            let warm = (-((u - 0.82 + shift) / 0.38).powi(2) - ((v - 0.13) / 0.34).powi(2)).exp();
            let pool = (-((u - 0.12) / 0.52).powi(2) - ((v - 0.88 + shift) / 0.36).powi(2)).exp();
            let grain = (((x * 73 + y * 137) % 101) as f32 / 101.0 - 0.5) * 0.7;
            let rgb = if dark {
                [
                    24.0 + 18.0 * soft + 35.0 * warm + 17.0 * ridge,
                    33.0 + 25.0 * soft + 8.0 * warm + 23.0 * pool + 31.0 * ridge,
                    43.0 + 32.0 * soft + 6.0 * warm + 18.0 * pool + 38.0 * ridge,
                ]
            } else {
                [
                    225.0 - 43.0 * ribbon + 23.0 * ridge + 18.0 * warm - 20.0 * pool,
                    234.0 - 22.0 * ribbon + 18.0 * ridge + 5.0 * warm - 7.0 * pool,
                    240.0 - 9.0 * ribbon + 13.0 * ridge - 13.0 * warm - 15.0 * pool,
                ]
            };
            pixels.extend(rgb.map(|c| (c + grain).clamp(0.0, 255.0) as u8));
            pixels.push(255);
        }
    }
    pixels
}

fn optical_material(reading: bool) -> Material {
    let mut m = Material::REGULAR;
    m.refraction = if reading { 18.0 } else { 30.0 };
    m.depth = if reading { 12.0 } else { 16.0 };
    m.dispersion = 0.12;
    m.blur = if reading { 3.0 } else { 1.1 };
    m.haze = if reading { 0.64 } else { 0.24 };
    m.haze_radius = 24.0;
    m.light_range = if reading { (0.73, 0.98) } else { (0.46, 0.98) };
    m.dark_range = if reading { (0.055, 0.19) } else { (0.04, 0.32) };
    m.saturation = 0.86;
    m.rim = if reading { 0.18 } else { 0.27 };
    m.rim_base = 0.025;
    m.dark_edge = 0.22;
    m.inner_glow = 0.10;
    m.shadow = if reading { 0.08 } else { 0.12 };
    m.shadow_radius = 16.0;
    m.shadow_y = 5.0;
    m.glass_tint_response = 1.0;
    m
}

fn fit_rect(area: Rect, size: Vec2) -> Rect {
    let scale = (area.width() / size.x).min(area.height() / size.y).min(1.0);
    Rect::from_center_size(area.center(), size * scale)
}
fn copy_button(ui: &mut Ui, label: &str, dark: bool) -> Response {
    let response = ui.allocate_response(vec2(110.0, 28.0), Sense::Click);
    ui.focusable(response.id);
    let foreground = Color::hex(if dark { 0xd8fae8 } else { 0x143e2d });
    let fill = Color::hex(if dark { 0x315f49 } else { 0xcce5d5 });
    ui.painter().fill(response.rect, 6.0, fill);
    if response.hovered || response.held {
        ui.painter().fill(
            response.rect,
            6.0,
            foreground.fade(if response.held { 0.17 } else { 0.07 }),
        );
    }
    ui.painter().stroke(
        response.rect,
        6.0,
        0.7,
        Color::WHITE.fade(if dark { 0.15 } else { 0.65 }),
    );
    ui.painter().icon(
        vec2(response.rect.min.x + 17.0, response.rect.center().y),
        16.0,
        Icon::Copy,
        foreground,
    );
    let text = ui.layout_text(label, &TextStyle::new(13.0).weight(Weight::Semibold));
    ui.painter().text(
        vec2(
            response.rect.min.x + 32.0,
            response.rect.center().y - text.size.y / 2.0,
        ),
        &text,
        foreground,
    );
    ui.focus_ring(response.id, response.rect, 6.0);
    response
}
fn platform_key(mac: &'static str, other: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
}
fn delete_button(ui: &mut Ui, dark: bool) -> Response {
    let r = ui.allocate_response(vec2(112.0, 28.0), Sense::Click);
    ui.focusable(r.id);
    let fill = Color::hex(if dark { 0x713f39 } else { 0xa62b25 });
    let foreground = Color::hex(if dark { 0xffe5de } else { 0xffffff });
    ui.painter().fill(r.rect, 6.0, fill);
    if r.hovered || r.held {
        ui.painter().fill(r.rect, 6.0, foreground.fade(0.1));
    }
    ui.painter().icon(
        vec2(r.rect.min.x + 17.0, r.rect.center().y),
        15.0,
        Icon::Trash,
        foreground,
    );
    let text = ui.layout_text("删除记录", &TextStyle::new(13.0).weight(Weight::Semibold));
    ui.painter().text(
        vec2(r.rect.min.x + 32.0, r.rect.center().y - text.size.y * 0.5),
        &text,
        foreground,
    );
    ui.focus_ring(r.id, r.rect, 6.0);
    if let Some(n) = ui.access(r.id, rust_glass::accessibility::Role::Button, r.rect) {
        n.label("删除记录");
    }
    r
}
fn category_tab(
    ui: &mut Ui,
    label: &str,
    selected: bool,
    width: f32,
    ink: Color,
    muted: Color,
    accent: Color,
) -> Response {
    let r = ui.allocate_response(vec2(width, 27.0), Sense::Click);
    ui.focusable(r.id);
    if selected {
        ui.glass(
            r.id.with("selection"),
            r.rect,
            9.0,
            optical_material(false),
            false,
        );
        ui.painter().fill(
            rect(
                r.rect.min.x + 15.0,
                r.rect.max.y - 2.0,
                r.rect.width() - 30.0,
                2.0,
            ),
            1.0,
            accent,
        );
    }
    let text = ui.layout_text(
        label,
        &TextStyle::new(13.0).weight(if selected {
            Weight::Semibold
        } else {
            Weight::Medium
        }),
    );
    ui.painter().text(
        r.rect.center() - text.size * 0.5,
        &text,
        if selected { ink } else { muted },
    );
    ui.focus_ring(r.id, r.rect, 5.0);
    if let Some(n) = ui.access(r.id, rust_glass::accessibility::Role::Tab, r.rect) {
        n.label(label).selected(selected);
    }
    r
}
fn tip(ui: &mut Ui, response: &Response, label: &str) {
    if let Some(node) = ui.access(
        response.id,
        rust_glass::accessibility::Role::Button,
        response.rect,
    ) {
        node.label(label);
    }
    if response.hovered {
        tooltip(ui.ctx, response.id.with("tip"), response.rect, label);
    }
}

pub fn copy_range(core: &Shared, id: u64, start: usize, end: usize) -> Result<(), String> {
    let data = core.snapshot();
    let text = data
        .items
        .iter()
        .find(|entry| entry.id == id)
        .and_then(|entry| entry.text.as_deref())
        .ok_or("这条记录已不存在")?;
    let selection = text
        .get(start..end)
        .filter(|s| !s.is_empty())
        .ok_or("请选择要复制的文字")?;
    core.lock()
        .write(&clipnest::history::Content::Text(selection.into()))
}

impl App for Frontend {
    fn setup(&mut self, ctx: &mut Context) {
        ctx.set_accessibility(true);
        self.inbox.lock().unwrap().waker = ctx.waker();
        if self.preview_core.is_some() {
            // A Finder-launched standalone preview must make its window key,
            // rather than merely map a visible but inactive Metal surface.
            ctx.show_window();
        }
        if std::env::args().any(|a| a == "--glass-smoke") {
            self.smoke_deadline =
                Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
        }
    }
    fn images_lost(&mut self, _: &mut Context) {
        self.images.clear();
        self.thumbs.clear();
        self.backdrops.clear();
    }
    fn close_requested(&mut self, ctx: &mut Context) -> bool {
        if self.preview_core.is_some() {
            return true;
        }
        ctx.hide_window();
        self.send(Command::Hide);
        false
    }
    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        if self.delete.is_some()
            && !self.delete_focus
            && ctx.input.key_once(Key::Enter)
            && !self.delete_action_id.is_some_and(|id| ctx.shows_focus(id))
        {
            ctx.input.take_key(Key::Enter);
            self.delete = None;
        }
        #[cfg(target_os = "macos")]
        if self.preview_core.is_some() && !self.preview_activation_requested {
            if let Some(mtm) = objc2::MainThreadMarker::new() {
                let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
                if app.windows().iter().any(|w| w.isVisible()) {
                    app.setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Regular);
                    app.unhide(None);
                    app.activate();
                    self.preview_activation_requested = true;
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                }
            }
        }
        if let Some(path) = self.presentation_check.as_ref().filter(|_| self.data.demo) {
            #[allow(unused_mut)] // macOS appends only its own native-window state.
            let mut evidence = serde_json::json!({"native_frame_presented": info.gpu.passes > 0, "gpu_passes": info.gpu.passes, "window_points": [ctx.screen.width(), ctx.screen.height()], "isolated_demo": self.data.demo, "system_clipboard_enabled": false, "single_process": self.preview_core.is_some()});
            evidence["renderer"] = "glass".into();
            evidence["version"] = env!("CARGO_PKG_VERSION").into();
            #[cfg(target_os = "macos")]
            if let Some(mtm) = objc2::MainThreadMarker::new() {
                // Observe this app only, as a self-check, without accessibility
                // APIs, screenshots, input synthesis, or other applications.
                let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
                evidence["native_active"] = app.isActive().into();
                evidence["native_hidden"] = app.isHidden().into();
                evidence["activation_policy"] = format!("{:?}", app.activationPolicy()).into();
                evidence["native_window_count"] = app.windows().len().into();
                evidence["native_visible"] = app.windows().iter().any(|w| w.isVisible()).into();
                evidence["on_active_space"] =
                    app.windows().iter().any(|w| w.isOnActiveSpace()).into();
                evidence["occlusion_state"] = app
                    .windows()
                    .iter()
                    .map(|w| format!("{:?}", w.occlusionState()))
                    .collect::<Vec<_>>()
                    .into();
            }
            let _ = std::fs::write(path, evidence.to_string());
            if info.gpu.passes > 0 {
                self.presentation_check = None;
            }
        }
        if let Some(deadline) = self.smoke_deadline {
            if std::time::Instant::now() >= deadline {
                self.send(Command::Quit);
                self.smoke_deadline = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        for message in std::mem::take(&mut self.inbox.lock().unwrap().messages) {
            match message {
                Message::Data(data) => {
                    self.data = data;
                    self.filter_cache.borrow_mut().take();
                }
                Message::Visible(true) => ctx.show_window(),
                Message::Visible(false) => ctx.hide_window(),
            }
        }
        if self.feedback != self.last_feedback && !self.feedback.is_empty() {
            ctx.toast(None, self.feedback.clone());
            self.last_feedback = self.feedback.clone();
        }
        self.load_images(ctx);
        if self.focused != ctx.input.focused {
            self.focused = ctx.input.focused;
            self.send(Command::Focus(self.focused));
        }
        ctx.theme.dark = self.dark;
        ctx.theme.accent = self.accent();
        ctx.theme.body_size = 13.0;
        ctx.theme.caption_size = 11.0;
        ctx.theme.control_height = 28.0;
        ctx.theme.spacing = 5.0;
        // One-line text editors otherwise interpret Up/Down as Home/End.
        // Reserve history arrows before drawing search, except while a menu/control owns them.
        let owns_keys = self.menu_ids.iter().any(|id| ctx.popup_open(*id))
            || self.control_ids.iter().any(|id| ctx.shows_focus(*id));
        let arrow_step = if !owns_keys
            && self.delete.is_none()
            && ctx.input.preedit.is_none()
            && ctx.input.text.is_empty()
        {
            if ctx.input.take_key(Key::Down) {
                Some(1_isize)
            } else if ctx.input.take_key(Key::Up) {
                Some(-1_isize)
            } else {
                None
            }
        } else {
            None
        };
        let w = ctx.screen.width();
        let h = ctx.screen.height();
        let narrow = w < 740.0;
        // Original, app-owned optical field. Never a desktop capture or wallpaper.
        // Cached until device loss; idle frames do no generation or texture upload.
        let key = (self.dark, self.backdrop_alt);
        let background = *self.backdrops.entry(key).or_insert_with(|| {
            ctx.add_image(960, 640, optical_backdrop(self.dark, self.backdrop_alt))
        });
        let screen = ctx.screen;
        ctx.background().image(
            screen,
            0.0,
            background,
            rect(0.0, 0.0, 1.0, 1.0),
            Color::WHITE,
        );
        ctx.theme.regular = optical_material(false);
        ctx.theme.thick = optical_material(true);
        if ctx
            .input
            .keys
            .iter()
            .any(|(key, m)| *key == Key::Char('f') && m.command && m.ctrl)
        {
            ctx.toggle_fullscreen();
        }
        let focus_search = ctx
            .input
            .keys
            .iter()
            .any(|(key, m)| *key == Key::Char('f') && m.command && !m.ctrl);
        if focus_search {
            self.detail = false;
        }
        region(ctx, "brand", rect(96.0, 8.0, w - 112.0, 29.0), |ui| {
            ui.horizontal(|ui| {
                if narrow && self.detail {
                    let back = ui.add(Button::new("返回").icon(Icon::ChevronLeft).plain());
                    if back.clicked {
                        self.detail = false;
                    }
                } else {
                    ui.styled_text(
                        "拾片",
                        TextStyle::new(19.0).weight(Weight::Bold),
                        self.ink(),
                    );
                }
                if !narrow {
                    self.search_tools(ui, false, w, focus_search);
                }
                ui.spacer();
                let theme = ui
                    .add(Button::icon_only(if self.dark { Icon::Sun } else { Icon::Moon }).plain());
                tip(ui, &theme, "切换浅色 / 深色外观");
                if theme.clicked {
                    self.dark = !self.dark;
                }
                let mut setting = None;
                let settings = MenuButton::new("设置")
                    .icon(Icon::Gear)
                    .menu_width(250.0)
                    .show(ui, |ui| {
                        ui.caption("快捷设置 · 复用现有偏好");
                        if ui
                            .add(
                                MenuItem::new("截图后打开编辑器")
                                    .checked(self.data.edit_after_capture),
                            )
                            .clicked
                        {
                            setting = Some(0);
                        }
                        if ui
                            .add(MenuItem::new("记住记录状态").checked(self.data.remember))
                            .clicked
                        {
                            setting = Some(1);
                        }
                        if ui
                            .add(MenuItem::new("切换光影底景").icon(Icon::Sun))
                            .clicked
                        {
                            setting = Some(5);
                        }
                        if ui
                            .add(
                                MenuItem::new("减少透明度")
                                    .checked(ui.ctx.theme.reduce_transparency),
                            )
                            .clicked
                        {
                            setting = Some(6);
                        }
                        if ui
                            .add(MenuItem::new("减少动态").checked(ui.ctx.theme.reduce_motion))
                            .clicked
                        {
                            setting = Some(7);
                        }
                        if self.data.demo
                            && ui
                                .add(
                                    MenuItem::new(if narrow {
                                        "标准窗口预览"
                                    } else {
                                        "最小窗口预览"
                                    })
                                    .icon(Icon::Window),
                                )
                                .clicked
                        {
                            setting = Some(8);
                        }
                        ui.separator();
                        if ui
                            .add(
                                MenuItem::new(if self.data.demo {
                                    "完整设置（正式模式）"
                                } else {
                                    "完整设置与授权…"
                                })
                                .icon(Icon::Gear),
                            )
                            .clicked
                        {
                            setting = Some(2);
                        }
                        if ui
                            .add(
                                MenuItem::new(if self.data.demo {
                                    "原版工具（正式模式）"
                                } else {
                                    "原版完整工具"
                                })
                                .icon(Icon::Grid),
                            )
                            .clicked
                        {
                            setting = Some(3);
                        }
                        if self.data.demo
                            && ui
                                .add(MenuItem::new("退出隔离演示").icon(Icon::Close))
                                .clicked
                        {
                            setting = Some(4);
                        }
                    });
                self.menu_ids.push(settings.id);
                if setting.is_some() {
                    ui.ctx.set_popup(settings.id, false);
                }
                match setting {
                    Some(0) => {
                        self.action(CoreAction::EditAfterCapture(!self.data.edit_after_capture))
                    }
                    Some(1) => self.action(CoreAction::Remember(!self.data.remember)),
                    Some(2) => self.send(Command::Settings),
                    Some(3) => self.send(Command::Legacy),
                    Some(4) => self.send(Command::Quit),
                    Some(5) => self.backdrop_alt = !self.backdrop_alt,
                    Some(6) => ui.ctx.theme.reduce_transparency = !ui.ctx.theme.reduce_transparency,
                    Some(7) => ui.ctx.theme.reduce_motion = !ui.ctx.theme.reduce_motion,
                    Some(8) => {
                        self.detail = !narrow;
                        let (width, height) = if narrow {
                            (980.0, 650.0)
                        } else {
                            (460.0, 440.0)
                        };
                        ui.ctx.resize_window(width, height);
                    }
                    _ => {}
                }
            });
        });
        if narrow && !self.detail {
            Panel::new("navigation", rect(12.0, 43.0, w - 24.0, 42.0))
                .padding(7.0)
                .corner(15.0)
                .material(optical_material(false))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        self.search_tools(ui, narrow, w, focus_search);
                    });
                });
        }
        if !narrow || !self.detail {
            region(
                ctx,
                "categories",
                rect(
                    16.0,
                    if narrow { 93.0 } else { 54.0 },
                    if narrow { w - 32.0 } else { 350.0 },
                    27.0,
                ),
                |ui| {
                    ui.horizontal(|ui| {
                        for (i, label) in
                            ["全部", "文字", "图片", "截图", "收藏"].iter().enumerate()
                        {
                            let r = category_tab(
                                ui,
                                label,
                                self.category == i,
                                if narrow { 72.0 } else { 61.0 },
                                self.ink(),
                                self.muted(),
                                self.accent(),
                            );
                            if r.clicked {
                                self.category = i;
                                self.select(None);
                                self.detail = false;
                                self.keyboard_scroll = Some(0);
                            }
                        }
                    });
                },
            );
        }
        let rows = self.rows();
        self.reconcile(&rows);
        let existing_popup = self.menu_ids.iter().any(|id| ctx.popup_open(*id));
        self.menu_ids.clear();
        let popup_open = existing_popup
            || ctx
                .access_nodes()
                .iter()
                .any(|node| node.expanded == Some(true));
        let keyboard_control = self.control_ids.iter().any(|id| ctx.shows_focus(*id));
        if !popup_open
            && !keyboard_control
            && self.delete.is_none()
            && ctx.input.preedit.is_none()
            && ctx.input.text.is_empty()
        {
            let at = rows
                .iter()
                .position(|r| Some(r.id) == self.selected)
                .unwrap_or(0);
            let next = arrow_step.map(|step| {
                at.saturating_add_signed(step)
                    .min(rows.len().saturating_sub(1))
            });
            if let Some(next) = next {
                self.select(rows.get(next).map(|r| r.id));
                self.keyboard_selection = true;
                self.keyboard_scroll = Some(next);
                ctx.request_repaint();
            }
            if ctx.input.take_key(Key::Escape) {
                if self.zoom {
                    self.zoom = false;
                } else if self.detail && narrow {
                    self.detail = false;
                } else if !self.query.is_empty() {
                    self.query.clear();
                    self.select(None);
                    self.keyboard_scroll = Some(0);
                } else {
                    self.send(Command::Hide);
                }
                ctx.request_repaint();
            }
            for (key, m) in ctx.input.keys.clone() {
                if m.command {
                    if let Some(row) = rows.iter().find(|r| Some(r.id) == self.selected) {
                        match key {
                            Key::Char('d') => {
                                self.action(CoreAction::Favorite(row.id, !row.favorite))
                            }
                            Key::Char('e') if row.png.is_some() => {
                                self.action(CoreAction::Edit(row.id))
                            }
                            Key::Char('t') => self.action(CoreAction::Translate(row.id)),
                            Key::Char('c') => self.copy_selection(),
                            Key::Backspace => self.request_delete(row.id),
                            _ => {}
                        }
                    }
                }
            }
        }
        let top = if narrow && self.detail {
            48.0
        } else if narrow {
            132.0
        } else {
            93.0
        };
        let bottom = h - 30.0;
        let list_w = if narrow {
            w - 32.0
        } else {
            (w * 0.35).clamp(300.0, 365.0)
        };
        if !narrow || !self.detail {
            let mut visible_ids = Vec::new();
            Panel::new(
                "history",
                rect(12.0, top - 4.0, list_w + 8.0, bottom - top + 4.0),
            )
            .corner(18.0)
            .padding(8.0)
            .material(optical_material(false))
            .order(Order::Content)
            .show(ctx, |ui| {
                ui.styled_text(
                    &format!(
                        "{} · {} 条",
                        if self.query.trim().is_empty() {
                            "最近拾取"
                        } else {
                            "搜索结果"
                        },
                        rows.len()
                    ),
                    TextStyle::new(11.0).weight(Weight::Medium),
                    self.muted(),
                );
                ui.space(5.0);
                if rows.is_empty() {
                    ui.space(22.0);
                    let (title, hint, next) = if !self.query.trim().is_empty() {
                        (
                            "没有找到相关内容",
                            "试试短一些的关键词，或清空搜索。",
                            "清空搜索",
                        )
                    } else if self.category != 0 {
                        (
                            "这个分类还没有内容",
                            "切换到全部，继续查看其他记录。",
                            "查看全部",
                        )
                    } else if self.data.demo {
                        (
                            "演示历史为空",
                            "这里仅展示虚构样例，未读取系统剪贴板。",
                            "恢复演示样例",
                        )
                    } else {
                        (
                            "准备拾取第一条内容",
                            "开始记录后，再复制一段文字或截一张图。",
                            "开始记录",
                        )
                    };
                    ui.subheading(title);
                    ui.styled_text(
                        hint,
                        TextStyle::new(12.0).wrap(ui.available_width()),
                        self.muted(),
                    );
                    if ui.button(next).clicked {
                        if !self.query.trim().is_empty() {
                            self.query.clear();
                        } else if self.category != 0 {
                            self.category = 0;
                        } else if self.data.demo {
                            self.send(Command::ResetDemo);
                        } else {
                            self.action(CoreAction::Toggle);
                        }
                    }
                }
                if let Some(at) = self.keyboard_scroll.take() {
                    rust_glass::widgets::scroll::set_scroll_offset(
                        ui,
                        "history-list",
                        vec2(0.0, (at as f32 * 71.0 - (bottom - top - 95.0)).max(0.0)),
                    );
                }
                ScrollArea::new()
                    .id("history-list")
                    .height((bottom - top - 27.0).max(30.0))
                    .show_rows(ui, 66.0, rows.len(), |ui, range| {
                        for row in &rows[range] {
                            visible_ids.push(row.id);
                            self.draw_row(ui, row);
                        }
                    });
            });
            self.thumbs.retain(|id, (image, _)| {
                let keep = visible_ids.contains(id);
                if !keep {
                    ctx.remove_image(*image);
                }
                keep
            });
        }
        if !narrow || self.detail {
            let x = if narrow { 12.0 } else { list_w + 34.0 };
            let preview_top = if narrow { top } else { 54.0 };
            let area = rect(x, preview_top, w - x - 12.0, bottom - preview_top);
            Panel::new("preview", area)
                .corner(18.0)
                .padding(12.0)
                .material(optical_material(true))
                .order(Order::Content)
                .show(ctx, |ui| {
                    if let Some(row) = rows.iter().find(|r| Some(r.id) == self.selected) {
                        self.preview(ui, row, area.height() - 24.0);
                    } else {
                        ui.styled_text(
                            "选择一条内容，预览后直接复用。",
                            TextStyle::new(13.0),
                            self.muted(),
                        );
                    }
                });
        }
        region(ctx, "status", rect(16.0, h - 25.0, w - 32.0, 22.0), |ui| {
            ui.horizontal(|ui| {
                if self.data.demo {
                    ui.styled_text(
                        if narrow {
                            "隔离演示 · 未读取剪贴板"
                        } else {
                            "未读取系统剪贴板"
                        },
                        TextStyle::new(10.0),
                        self.muted(),
                    );
                } else {
                    if ui
                        .add(
                            Button::new(if self.data.recording {
                                "暂停记录"
                            } else {
                                "开始记录"
                            })
                            .plain(),
                        )
                        .clicked
                    {
                        self.action(CoreAction::Toggle);
                    }
                }
                ui.spacer();
                ui.styled_text(
                    if !self.feedback.is_empty() {
                        &self.feedback
                    } else if !self.data.notice.is_empty() {
                        &self.data.notice
                    } else if narrow {
                        "↑↓ 选择 · ↵ 复制"
                    } else {
                        "↑↓ 选择 · ↵ 复制 · ⌘D 收藏 · 更多操作见菜单"
                    },
                    TextStyle::new(10.0).truncate((w - 245.0).max(80.0)),
                    self.muted(),
                );
            });
        });
        let control = ctx.access_nodes().iter().any(|n| {
            (n.role.clickable() || n.role == rust_glass::accessibility::Role::ListItem)
                && ctx.shows_focus(n.id)
        });
        if self.delete.is_none()
            && !popup_open
            && !control
            && ctx.input.preedit.is_none()
            && ctx.input.text.is_empty()
            && ctx.input.take_key(Key::Enter)
        {
            if let Some(id) = self.selected {
                self.action(if ctx.input.modifiers.shift {
                    CoreAction::CopyText(id)
                } else {
                    CoreAction::Copy(id)
                });
            }
        }
        if let Some(id) = self.delete {
            let mut open = true;
            let mut decision = None;
            modal(ctx, Id::new("confirm-delete"), &mut open, 320.0, |ui| {
                ui.subheading("删除这条记录？");
                ui.styled_text(
                    "仅从历史移除，系统剪贴板不变。",
                    TextStyle::new(13.0).wrap(ui.available_width()),
                    self.ink(),
                );
                ui.space(8.0);
                ui.horizontal_right(|ui| {
                    let cancel = ui.add(Button::new("取消").width(100.0));
                    if self.delete_focus {
                        ui.ctx.move_focus_to(cancel.id);
                        self.delete_focus = false;
                    }
                    if cancel.clicked {
                        decision = Some(false);
                    }
                    let danger = delete_button(ui, self.dark);
                    self.delete_action_id = Some(danger.id);
                    if !ui.ctx.shows_focus(danger.id) {
                        ui.painter()
                            .stroke(cancel.rect, Corner::Capsule, 1.0, self.accent());
                    }
                    if danger.clicked {
                        decision = Some(true);
                    }
                });
            });
            match decision {
                Some(true) => {
                    self.confirm_delete(id);
                    self.delete = None;
                }
                Some(false) => self.delete = None,
                None if !open => self.delete = None,
                _ => {}
            }
        }
        self.control_ids = ctx
            .access_nodes()
            .iter()
            .filter(|n| n.role.clickable())
            .map(|n| n.id)
            .collect();
        if self.exit_requested {
            ctx.close_window();
        }
    }
}

/// The separately compiled .app entry is isolated regardless of all arguments.
#[allow(dead_code)] // Called by clipnest-preview; the normal desktop keeps its own entry.
pub fn run_preview() -> Result<(), String> {
    let args: Vec<_> = std::env::args().collect();
    if let Some(at) = args.iter().position(|a| a == "--glass-capture") {
        return capture(args.get(at + 1).map(String::as_str).ok_or("缺少输出目录")?);
    }
    let (sender, _) = futures_channel::mpsc::unbounded();
    let core = crate::state::Core::new(demo_model()?, sender, None);
    if !core.lock().demo {
        return Err("隔离模式校验失败".into());
    }
    let mut previews = HashMap::new();
    let mut app = Frontend::new(Data::from_core(&core, &mut previews), false);
    app.preview_core = Some(core);
    app.preview_images = previews;
    app.selected = app
        .data
        .rows
        .iter()
        .find(|r| r.kind == "shot")
        .map(|r| r.id);
    if let Some(at) = args.iter().position(|a| a == "--preview-check") {
        app.presentation_check = args.get(at + 1).map(std::path::PathBuf::from);
    }
    run(
        Options {
            title: "拾片 · Liquid Glass 隔离演示".into(),
            size: (980.0, 650.0),
            min_size: Some((460.0, 440.0)),
            unified_titlebar: cfg!(target_os = "macos"),
            allow_system_clipboard: false,
            visible: true,
            ..Default::default()
        },
        app,
    )
}

/// Returns before any native backend initialization in the renderer process.
pub fn child_entry() -> bool {
    let args: Vec<_> = std::env::args().collect();
    if let Some(at) = args.iter().position(|a| a == "--glass-capture") {
        let result = capture(
            args.get(at + 1)
                .map(String::as_str)
                .unwrap_or("/tmp/clipnest-glass-captures"),
        );
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return true;
    }
    if !args.iter().any(|a| a == "--glass-view") {
        return false;
    }
    let mut app = Frontend::new(Data::default(), false);
    if args.iter().any(|a| a == "--demo") {
        if let Some(at) = args.iter().position(|a| a == "--glass-check") {
            app.presentation_check = args.get(at + 1).map(std::path::PathBuf::from);
        }
    }
    let inbox = app.inbox.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Ok(message) = serde_json::from_str(&line) {
                // Winit may synchronously dispatch onto the macOS main thread.
                // Never hold the inbox lock while waking a frame that reads it.
                let waker = {
                    let mut inbox = inbox.lock().unwrap();
                    inbox.messages.push(message);
                    inbox.waker.clone()
                };
                if let Some(waker) = waker {
                    waker.wake();
                }
            }
        }
        std::process::exit(0);
    });
    if let Err(e) = run(
        Options {
            title: "拾片 · rust-glass".into(),
            unified_titlebar: cfg!(target_os = "macos"),
            size: (980.0, 650.0),
            min_size: Some((460.0, 440.0)),
            visible: false,
            allow_system_clipboard: !args.iter().any(|a| a == "--demo"),
            ..Default::default()
        },
        app,
    ) {
        eprintln!("{e}");
    }
    true
}

pub fn demo_model() -> Result<crate::state::Model, String> {
    let mut model = crate::state::demo()?;
    if let Some(id) = model
        .history
        .items
        .iter()
        .find(|e| e.kind == "shot")
        .map(|e| e.id)
    {
        model.history.finish(id, "松林手记 · 封面草案\nPine Notes · A quiet place for ideas\n示例识别文字，用于验证搜索、预览与复制。".into())?;
    }
    for text in [
        "Release checklist · v1.1\nReview the capture flow, verify keyboard navigation, and keep private data local.",
        "周三设计评审 / Design review\n14:30–15:00 · 讨论搜索与截图预览。\n会议链接：https://example.org/team/design",
        "阅读摘录 · 工具应该让人更快回到工作\n好的历史记录不仅是保存，更是帮助我们重新找到上下文。\nKeep the content clear, the controls quiet, and the next action close at hand.",
    ] {
        model.history.insert(clipnest::history::Content::Text(text.into()), false)?;
    }
    let id = model.history.items.first().map(|e| e.id);
    if let Some(id) = id {
        model.history.favorite(id, true)?;
    }
    for (i, entry) in model.history.items.iter_mut().enumerate() {
        entry.time = 1_798_602_600_000 - i as u64 * 7 * 60_000;
    }
    Ok(model)
}

fn capture(path: &str) -> Result<(), String> {
    use rust_glass::{
        accessibility::{Action as AccessAction, Role},
        headless::Headless,
        input::{Event as InputEvent, Modifiers},
    };
    fn click(host: &mut Headless, app: &mut Frontend, label: &str) -> Result<Id, String> {
        let id = host
            .ctx
            .access_nodes()
            .iter()
            .find(|n| n.label == label)
            .map(|n| n.id)
            .ok_or_else(|| format!("missing control: {label}"))?;
        host.step(
            app,
            1.0 / 60.0,
            &[InputEvent::Access(id, AccessAction::Click)],
        );
        host.settle(app, 0.35);
        Ok(id)
    }
    fn save(
        host: &Headless,
        path: &str,
        name: &str,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        image::save_buffer(
            std::path::Path::new(path).join(format!("{name}.png")),
            &host.pixels(),
            width,
            height,
            image::ColorType::Rgba8,
        )
        .map_err(|e| e.to_string())
    }
    std::fs::create_dir_all(path).map_err(|e| e.to_string())?;
    for (name, width, height, dark, detail, query) in [
        ("wide-light", 1960, 1300, false, false, ""),
        ("wide-dark", 1960, 1300, true, false, ""),
        ("background-shift", 1960, 1300, false, false, ""),
        ("settings-light", 1960, 1300, false, false, ""),
        ("settings-dark", 1960, 1300, true, false, ""),
        ("reduced-transparency", 1960, 1300, false, false, ""),
        ("menu-wide-light", 1960, 1300, false, false, ""),
        ("menu-wide-dark", 1960, 1300, true, false, ""),
        ("menu-narrow-light", 920, 880, false, true, ""),
        ("menu-narrow-dark", 920, 880, true, true, ""),
        ("delete-confirmation-dark", 1960, 1300, true, false, ""),
        ("narrow-light", 920, 1080, false, false, ""),
        ("narrow-detail-dark", 920, 1080, true, true, ""),
        ("minimum-detail", 920, 880, false, true, ""),
        ("minimum-detail-dark", 920, 880, true, true, ""),
        ("search", 1960, 1300, false, false, "松林"),
        ("no-results", 920, 1080, false, false, "不存在的关键词"),
        ("empty", 920, 1080, false, false, ""),
        ("filter-empty", 920, 1080, false, false, ""),
        ("long-text", 1960, 1300, false, false, ""),
        ("image-history", 1960, 1300, true, false, ""),
        ("extreme-wide", 1960, 1300, false, false, ""),
        ("extreme-tall", 920, 880, true, true, ""),
    ] {
        let (tx, _) = futures_channel::mpsc::unbounded();
        let mut model = demo_model()?;
        if name == "image-history" {
            for i in 0..40_u8 {
                let image = image::RgbaImage::from_fn(320, 180, |x, y| {
                    if y < 24 || (x > 20 && x < 140 && y > 45 && y < 130) {
                        image::Rgba([70 + i * 2, 135, 107, 255])
                    } else {
                        image::Rgba([218, 232, 219 + i / 2, 255])
                    }
                });
                model.history.insert(
                    clipnest::history::Content::Png(clipnest::history::encode(
                        &image::DynamicImage::ImageRgba8(image),
                    )?),
                    true,
                )?;
                let id = model.history.items[0].id;
                model
                    .history
                    .finish(id, format!("虚构界面片段 #{i:02}\n可见行缩略图缓存测试"))?;
            }
        }
        if name == "long-text" {
            model.history.insert(
                clipnest::history::Content::Text(format!(
                    "长标题：{}\n{}",
                    "内容空间与键盘导航".repeat(16),
                    "中英文长文 / Long-form notes\n这是一段可拖选的正文，搜索与复制保留全文。\n"
                        .repeat(400)
                )),
                false,
            )?;
        }
        if name.starts_with("extreme-") {
            let (w, h) = if name == "extreme-wide" {
                (4800, 360)
            } else {
                (360, 4800)
            };
            let pixels = image::RgbaImage::from_fn(w, h, |x, y| {
                if (x / 120 + y / 120) % 2 == 0 {
                    image::Rgba([36, 96, 76, 255])
                } else {
                    image::Rgba([153, 207, 175, 255])
                }
            });
            model.history.insert(
                clipnest::history::Content::Png(clipnest::history::encode(
                    &image::DynamicImage::ImageRgba8(pixels),
                )?),
                false,
            )?;
            let id = model.history.items[0].id;
            model.history.finish(
                id,
                format!("极端比例测试 · {w} × {h}\n适合窗口看全图，放大后双向滚动。"),
            )?;
        }
        let core = crate::state::Core::new(model, tx, None);
        let mut data = Data::from_core(&core, &mut HashMap::new());
        if name == "empty" {
            data.rows.clear();
        }
        let mut host = Headless::new(width, height, 2.0)?;
        let mut app = Frontend::new(data, true);
        app.selected =
            if name == "long-text" || name == "image-history" || name.starts_with("extreme-") {
                app.data.rows.first().map(|r| r.id)
            } else {
                app.data
                    .rows
                    .iter()
                    .find(|r| r.kind == "shot")
                    .map(|r| r.id)
            };
        if name == "filter-empty" {
            app.data.rows.iter_mut().for_each(|r| r.favorite = false);
            app.category = 4;
        }
        app.dark = dark;
        app.detail = detail;
        app.query = query.into();
        app.setup(&mut host.ctx);
        host.settle(&mut app, 0.7);
        save(&host, path, name, width, height)?;
        if name.starts_with("settings-") {
            click(&mut host, &mut app, "设置")?;
            save(&host, path, name, width, height)?;
        }
        if name == "background-shift" || name == "reduced-transparency" {
            click(&mut host, &mut app, "设置")?;
            click(
                &mut host,
                &mut app,
                if name == "background-shift" {
                    "切换光影底景"
                } else {
                    "减少透明度"
                },
            )?;
            save(&host, path, name, width, height)?;
        }
        if name.starts_with("menu-") {
            click(&mut host, &mut app, "更多")?;
            save(&host, path, name, width, height)?;
        }
        if name == "delete-confirmation-dark" {
            click(&mut host, &mut app, "更多")?;
            click(&mut host, &mut app, "删除这条记录…")?;
            save(&host, path, name, width, height)?;
            host.step(&mut app, 1.0 / 60.0, &[InputEvent::Key(Key::Enter)]);
            assert!(app.delete.is_none());
        }
        let uploads = app.uploads;
        for _ in 0..8 {
            host.step(&mut app, 1.0 / 60.0, &[]);
        }
        assert_eq!(
            app.uploads, uploads,
            "idle rows must not decode/upload again"
        );
        assert!(
            app.thumbs.len() <= 10 && app.images.len() <= 1,
            "visible-row GPU caches are bounded"
        );
        if name == "wide-light" || name == "wide-dark" {
            assert!(
                !host.ctx.wants_repaint(),
                "settled main window must not continuously repaint"
            );
            assert_eq!(
                app.backdrops.len(),
                1,
                "one cached procedural background per appearance"
            );
        }
        if name == "image-history" {
            eprintln!("image-history: {} source rows; {} visible thumbnails + {} preview; {uploads} cold uploads, zero repeated uploads over 8 idle frames", app.data.rows.len(), app.thumbs.len(), app.images.len());
            assert!(app.data.rows.len() >= 40 && app.thumbs.len() >= 5);
        }
        if name == "wide-light" {
            click(&mut host, &mut app, "切换浅色 / 深色外观")?;
            assert!(app.dark);
            save(&host, path, "theme-switched", width, height)?;
            click(&mut host, &mut app, "切换浅色 / 深色外观")?;
            assert!(!app.dark);
            click(&mut host, &mut app, "收藏")?;
            assert_eq!(app.category, 4);
            assert!(app.rows().iter().all(|r| r.favorite));
            save(&host, path, "filter-switched", width, height)?;
            click(&mut host, &mut app, "全部")?;
            assert_eq!(
                app.rows()
                    .iter()
                    .filter(|r| r.title() == "松林手记 · 封面草案")
                    .count(),
                2
            );
            host.step(
                &mut app,
                1.0 / 60.0,
                &[InputEvent::Key(Key::Down), InputEvent::Key(Key::Enter)],
            );
            assert!(matches!(
                app.sent.last(),
                Some(Command::Action(CoreAction::Copy(_)))
            ));
            let search = host
                .ctx
                .access_nodes()
                .iter()
                .find(|n| n.role == Role::SearchInput)
                .ok_or("missing search")?
                .rect
                .center();
            host.step(
                &mut app,
                1.0 / 60.0,
                &[InputEvent::PointerMoved(search), InputEvent::PointerDown],
            );
            host.step(&mut app, 1.0 / 60.0, &[InputEvent::PointerUp]);
            host.step(&mut app, 1.0 / 60.0, &[InputEvent::Text("松林".into())]);
            assert_eq!(app.query, "松林");
            host.step(&mut app, 1.0 / 60.0, &[InputEvent::Key(Key::Down)]);
            assert_eq!(
                app.selected,
                app.rows().get(1).map(|r| r.id),
                "search arrows navigate results"
            );
            host.step(&mut app, 1.0 / 60.0, &[InputEvent::Key(Key::Up)]);
            assert_eq!(app.selected, app.rows().first().map(|r| r.id));

            let image_row = host
                .ctx
                .access_nodes()
                .iter()
                .find(|n| n.role == Role::ListItem && n.label.starts_with("截图 "))
                .ok_or("missing image row")?
                .id;
            host.step(
                &mut app,
                1.0 / 60.0,
                &[InputEvent::Access(image_row, AccessAction::Click)],
            );
            host.settle(&mut app, 0.3);
            save(&host, path, "typed-search", width, height)?;
            let before = app.sent.len();
            host.step(
                &mut app,
                1.0 / 60.0,
                &[
                    InputEvent::Preedit("输入中".into(), None),
                    InputEvent::Key(Key::Enter),
                ],
            );
            assert_eq!(app.sent.len(), before, "IME Enter must not copy");
            host.step(
                &mut app,
                1.0 / 60.0,
                &[InputEvent::Preedit(String::new(), None)],
            );
            host.step(&mut app, 3.5, &[]);
            host.settle(&mut app, 0.4);
            let more = click(&mut host, &mut app, "更多")?;
            save(&host, path, "more-menu", width, height)?;
            assert!(host.ctx.popup_open(more));
            host.step(&mut app, 1.0 / 60.0, &[InputEvent::Key(Key::Escape)]);
            host.settle(&mut app, 0.3);
            assert!(
                !host.ctx.popup_open(more),
                "Escape closes menu without clearing query"
            );
            assert_eq!(app.query, "松林");
            click(&mut host, &mut app, "更多")?;
            click(&mut host, &mut app, "删除这条记录…")?;
            assert!(app.delete.is_some());
            assert!(
                !app.sent
                    .iter()
                    .any(|c| matches!(c, Command::Action(CoreAction::Remove(_)))),
                "delete requires confirmation"
            );
            save(&host, path, "delete-confirmation", width, height)?;
            host.step(&mut app, 1.0 / 60.0, &[InputEvent::Key(Key::Enter)]);
            host.settle(&mut app, 0.3);
            assert!(app.delete.is_none(), "default Enter cancels deletion");
            assert!(!app
                .sent
                .iter()
                .any(|c| matches!(c, Command::Action(CoreAction::Remove(_)))));

            click(&mut host, &mut app, "设置")?;
            save(&host, path, "quick-settings", width, height)?;
            click(&mut host, &mut app, "截图后打开编辑器")?;
            assert!(matches!(
                app.sent.last(),
                Some(Command::Action(CoreAction::EditAfterCapture(false)))
            ));
            // A focused menu button owns arrow keys; history must not steal them.
            let more_id = host
                .ctx
                .access_nodes()
                .iter()
                .find(|n| n.label == "更多")
                .ok_or("missing more")?
                .id;
            host.ctx.move_focus_to(more_id);
            host.step(&mut app, 1.0 / 60.0, &[InputEvent::Key(Key::Down)]);
            host.settle(&mut app, 0.3);
            assert!(host.ctx.popup_open(more_id), "keyboard opens more menu");
            host.step(&mut app, 1.0 / 60.0, &[InputEvent::Key(Key::Escape)]);
            host.settle(&mut app, 0.3);
            click(&mut host, &mut app, "设置")?;
            click(&mut host, &mut app, "退出隔离演示")?;
            assert!(matches!(app.sent.last(), Some(Command::Quit)));

            eprintln!("{}: same-name rows, Chinese search, IME, copy, menus, keyboard and delete guard passed; visible uploads={uploads}", host.describe());
        }
        if name == "narrow-light" {
            let id = host
                .ctx
                .access_nodes()
                .iter()
                .find(|n| n.role == Role::ListItem)
                .ok_or("missing row")?
                .id;
            host.step(
                &mut app,
                1.0 / 60.0,
                &[InputEvent::Access(id, AccessAction::Click)],
            );
            host.settle(&mut app, 0.2);
            assert!(app.detail);
            click(&mut host, &mut app, "返回")?;
            assert!(!app.detail);
            for _ in 0..7 {
                host.step(&mut app, 1.0 / 60.0, &[InputEvent::Key(Key::Down)]);
            }
            host.settle(&mut app, 0.2);
            save(&host, path, "keyboard-last-row", width, height)?;
            let selected = app.selected.ok_or("missing selection")?;
            assert_eq!(Some(selected), app.rows().last().map(|r| r.id));
            let node = host
                .ctx
                .access_nodes()
                .iter()
                .find(|n| {
                    n.role == Role::ListItem && n.label.contains(app.rows().last().unwrap().title())
                })
                .ok_or("selected row is not visible")?;
            assert!(node.rect.max.y < height as f32 / 2.0 - 25.0);
        }
        if name == "empty" {
            click(&mut host, &mut app, "恢复演示样例")?;
            assert!(matches!(app.sent.last(), Some(Command::ResetDemo)));
        }
        if name == "extreme-wide" {
            app.zoom = true;
            host.settle(&mut app, 0.3);
            save(&host, path, "extreme-wide-zoom", width, height)?;
        }
        if name == "long-text" {
            let row = app.rows()[0].clone();
            let body = host
                .ctx
                .access_nodes()
                .iter()
                .find(|n| n.label == "可选择的文字")
                .ok_or("missing selectable body")?
                .rect;
            host.step(
                &mut app,
                1.0 / 60.0,
                &[
                    InputEvent::PointerMoved(body.min + vec2(2.0, 8.0)),
                    InputEvent::PointerDown,
                ],
            );
            host.step(
                &mut app,
                1.0 / 60.0,
                &[InputEvent::PointerMoved(body.min + vec2(65.0, 8.0))],
            );
            host.step(&mut app, 1.0 / 60.0, &[InputEvent::PointerUp]);
            assert!(app
                .text_selection
                .is_some_and(|(id, a, b)| id == row.id && a != b));
            host.step(
                &mut app,
                1.0 / 60.0,
                &[
                    InputEvent::Modifiers(Modifiers {
                        command: true,
                        ..Default::default()
                    }),
                    InputEvent::Key(Key::Char('c')),
                ],
            );
            assert!(matches!(app.sent.last(), Some(Command::CopyRange { .. })));
            click(&mut host, &mut app, "下一段")?;
            assert_eq!(app.text_page, 1);
            save(&host, path, "long-text-next-page", width, height)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_owner_is_memory_only_and_exits_on_window_close() {
        let (tx, _) = futures_channel::mpsc::unbounded();
        let core = crate::state::Core::new(demo_model().unwrap(), tx, None);
        let mut app = Frontend::new(Data::from_core(&core, &mut HashMap::new()), false);
        app.preview_core = Some(core.clone());
        let id = app.data.rows[0].id;
        app.action(CoreAction::Favorite(id, false));
        assert!(!app.data.rows[0].favorite);
        app.send(Command::Action(CoreAction::Persist(true)));
        assert!(!core.snapshot().persistent);
        {
            let model = core.lock();
            assert!(model.demo && model.root.is_none());
        }
        let mut ctx = Context::new();
        assert!(
            app.close_requested(&mut ctx),
            "standalone close exits; no hidden host"
        );
        app.send(Command::Quit);
        assert!(app.exit_requested);
    }

    #[test]
    fn demo_blocks_system_tools_but_keeps_local_actions() {
        let (tx, _) = futures_channel::mpsc::unbounded();
        let core = crate::state::Core::new(demo_model().unwrap(), tx, None);
        let mut app = Frontend::new(Data::from_core(&core, &mut HashMap::new()), true);
        let shot = app.data.rows.iter().find(|r| r.kind == "shot").unwrap().id;
        for command in [
            Command::Settings,
            Command::Legacy,
            Command::Cast,
            Command::Translate,
            Command::Action(CoreAction::Translate(shot)),
            Command::Action(CoreAction::Edit(shot)),
        ] {
            app.send(command);
        }
        assert!(app.sent.is_empty());
        app.send(Command::Capture);
        assert_eq!(app.selected, Some(shot));
        assert!(app.detail && app.sent.is_empty());
        app.action(CoreAction::Remember(true));
        assert_eq!(app.sent, [Command::Action(CoreAction::Remember(true))]);
        core.perform(CoreAction::Remember(true)).unwrap();
        assert!(core.snapshot().remember && core.lock().path.as_os_str().is_empty());
    }

    #[test]
    fn range_copy_validates_utf8_and_preserves_the_original() {
        let (tx, _) = futures_channel::mpsc::unbounded();
        let core = crate::state::Core::new(demo_model().unwrap(), tx, None);
        let data = core.snapshot();
        let row = data.items.iter().find(|r| r.kind == "text").unwrap();
        let original = row.text.clone();
        copy_range(&core, row.id, 0, "阅读".len()).unwrap();
        assert!(copy_range(&core, row.id, 1, 4).is_err());
        assert!(copy_range(&core, row.id, 0, usize::MAX).is_err());
        assert_eq!(
            core.snapshot()
                .items
                .iter()
                .find(|r| r.id == row.id)
                .unwrap()
                .text,
            original
        );
    }

    #[test]
    fn search_filter_and_delete_keep_a_valid_nearby_selection() {
        let (tx, _) = futures_channel::mpsc::unbounded();
        let core = crate::state::Core::new(demo_model().unwrap(), tx, None);
        let mut previews = HashMap::new();
        let mut app = Frontend::new(Data::from_core(&core, &mut previews), true);
        let shot = app.data.rows.iter().find(|r| r.kind == "shot").unwrap().id;
        app.select(Some(shot));
        app.query = "  松林  ".into();
        let rows = app.rows();
        app.reconcile(&rows);
        assert_eq!(app.selected, Some(shot));
        app.query = "   ".into();
        assert_eq!(app.rows().len(), 8);
        app.category = 1;
        let rows = app.rows();
        app.reconcile(&rows);
        assert!(rows.iter().any(|r| Some(r.id) == app.selected));
        let removed = rows[2].id;
        app.select(Some(removed));
        app.confirm_delete(removed);
        let next = Some(rows[3].id);
        assert_eq!(app.selected, next);
        core.perform(CoreAction::Remove(removed)).unwrap();
        app.data = Data::from_core(&core, &mut previews);
        app.filter_cache.borrow_mut().take();
        let rows = app.rows();
        app.reconcile(&rows);
        assert_eq!(app.selected, next);
        app.query = "没有这个词".into();
        let rows = app.rows();
        app.reconcile(&rows);
        assert!(app.selected.is_none());
        app.query.clear();
        let rows = app.rows();
        app.reconcile(&rows);
        assert!(app.selected.is_some());
    }

    #[test]
    fn commands_reach_the_existing_history_and_demo_keeps_native_clipboard_untouched() {
        let (tx, _) = futures_channel::mpsc::unbounded();
        let core = crate::state::Core::new(demo_model().unwrap(), tx, None);
        let mut previews = HashMap::new();
        let data = Data::from_core(&core, &mut previews);
        let id = data
            .rows
            .iter()
            .find(|r| r.kind == "text" && !r.favorite)
            .unwrap()
            .id;
        let wire = serde_json::to_string(&Command::Action(CoreAction::Favorite(id, true))).unwrap();
        let Command::Action(action) = serde_json::from_str(&wire).unwrap() else {
            panic!("typed action expected")
        };
        core.perform(action).unwrap();
        let mut app = Frontend::new(Data::from_core(&core, &mut previews), true);
        app.category = 4;
        assert!(app.rows().iter().any(|r| r.id == id));
        core.perform(CoreAction::Copy(id)).unwrap();
        core.perform(CoreAction::Remove(id)).unwrap();
        assert!(!Data::from_core(&core, &mut previews)
            .rows
            .iter()
            .any(|r| r.id == id));
        let shot = data.rows.iter().find(|r| r.kind == "shot").unwrap().id;
        core.perform(CoreAction::Edit(shot)).unwrap();
        assert!(
            core.snapshot().editing.is_some(),
            "native editor uses the same Core"
        );
    }

    #[test]
    fn literal_search_keeps_the_tail_of_long_text_and_respects_image_categories() {
        let mut app = Frontend::new(
            Data {
                rows: vec![Row {
                    id: 1,
                    kind: "text".into(),
                    text: Arc::new(format!("{}TAIL末尾", "长".repeat(20_000))),
                    ..Default::default()
                }],
                ..Default::default()
            },
            true,
        );
        app.query = "tail末尾".into();
        assert_eq!(app.rows().len(), 1);
        app.category = 2;
        assert!(app.rows().is_empty());
    }
}
