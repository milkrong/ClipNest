//! Application state and every operation on it, independent of the interface.
use crate::{
    cast, editor,
    editor::Capture,
    native,
    search::Query,
    semantic,
    translate::{self, Direction, Offline, Online, Progress, Translation},
};
use clipnest::{
    embedding,
    embedding::Cache,
    history::{self, Content, Entry, History},
    memory,
};
use futures_channel::mpsc::UnboundedSender;
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    thread,
    time::Duration,
};

#[derive(Default, Serialize, Deserialize)]
pub struct Preferences {
    pub restore: Option<bool>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quick_copy: bool,
    #[serde(default, skip_serializing_if = "cast::Sound::is_silent")]
    pub sound: cast::Sound,
}
impl Preferences {
    fn load(path: &std::path::Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let dir = path.parent().ok_or("设置路径无效")?;
        std::fs::create_dir_all(dir).map_err(|_| "无法建立设置目录")?;
        std::fs::write(path, serde_json::to_vec(self).unwrap())
            .map_err(|_| "无法保存状态，下次启动前请检查目录权限".into())
    }
}
#[derive(Default)]
pub struct Model {
    pub history: History,
    pub prefs: Preferences,
    pub path: PathBuf,
    pub root: Option<PathBuf>,
    pub installing: bool,
    pub demo: bool,
    pub capture: Capture,
    pub edit_id: u64,
    pub cast: cast::Cast,
    pub saved: Option<cast::Saved>,
    pub translation: Option<Translation>,
    pub translation_run: u64,
    pub online: Online,
    /// Quit was requested while a recording was still being written.
    pub quitting: bool,
    pub notice: String,
    pub conflict: String,
}

impl Model {
    fn save(&self) -> Result<(), String> {
        if self.demo {
            Ok(())
        } else {
            self.prefs.save(&self.path)
        }
    }
    /// Kept apart from the preferences because it holds a key.
    pub fn online_path(&self) -> PathBuf {
        self.path.with_file_name("translate.json")
    }
    pub fn toggle(&mut self) -> Result<(), String> {
        let on = self.history.seen.is_none();
        let result = self
            .history
            .set_recording(on, || if self.demo { 0 } else { native::change() });
        if self.prefs.restore.is_some() {
            self.prefs.restore = Some(self.history.seen.is_some());
            self.save()?
        }
        result
    }
    pub fn write(&mut self, value: &Content) -> Result<(), String> {
        if self.demo {
            return Ok(());
        }
        if !native::write(value) {
            return Err("写入剪贴板失败，请重试".into());
        }
        if self.history.seen.is_some() {
            self.history.seen = Some(native::change())
        }
        Ok(())
    }
    pub fn start(&mut self) {
        if self.prefs.restore == Some(true) {
            if let Err(e) = self.toggle() {
                self.notice = e
            }
        }
    }
    fn find(&self, id: u64) -> Option<&Entry> {
        self.history.items.iter().find(|e| e.id == id)
    }
}

/// What the desktop shell must do after the state changed. Sent to the main thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    #[cfg(feature = "glass")]
    Glass(crate::glass::Command),
    Changed,
    Show,
    Hide,
    /// The history shortcut: hides a focused panel, shows it otherwise.
    Panel,
    Capture,
    /// Selects an area and translates its text.
    Translate,
    /// Starts or stops a screen recording.
    Cast,
    Toggle,
    Quit,
}

/// Small state changes requested by the interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Toggle,
    Edit(u64),
    CancelEdit(u64),
    EditAfterCapture(bool),
    Persist(bool),
    Favorite(u64, bool),
    Mcp(bool),
    Share(u64, bool),
    Semantic(bool),
    Remember(bool),
    Login(bool),
    Clear,
    Remove(u64),
    Copy(u64),
    CopyText(u64),
    Dismiss,
    Downloads,
    ModelSource,
    ModelFolder,
    Translate(u64),
    Reverse,
    Retry,
    /// Tries the open text again with the offline model.
    Offline,
    DownloadTranslator,
    CopyTranslation,
    CloseTranslation,
    Online(bool),
    TranslatorFolder,
    SystemSound(bool),
    Microphone(bool),
    PlayCast,
    RevealCast,
    CastFolder,
}

/// One consistent view of the state for rendering.
#[derive(Clone, Default)]
pub struct Snapshot {
    pub items: Vec<Arc<Entry>>,
    pub storage_available: bool,
    pub persistent: bool,
    pub mcp: bool,
    pub semantic: bool,
    pub installing: bool,
    pub ready: bool,
    pub model_dir: Option<PathBuf>,
    pub model_url: String,
    pub pending: usize,
    pub server: Option<PathBuf>,
    pub recording: bool,
    pub remember: bool,
    pub edit_after_capture: bool,
    pub editing: Option<u64>,
    pub login: bool,
    pub cast: cast::Status,
    pub saved: Option<cast::Saved>,
    pub sound: cast::Sound,
    pub translation: Option<Translation>,
    pub translators: Vec<(Direction, bool)>,
    pub online: bool,
    /// The host of the online service, once it is set up.
    pub service: Option<String>,
    pub notice: String,
    pub conflict: String,
    pub demo: bool,
}

pub struct Core {
    model: Mutex<Model>,
    pub cache: Cache,
    pub offline: Offline,
    /// Held while a translation model is downloaded.
    pub downloading: Mutex<()>,
    events: UnboundedSender<Event>,
    autostart: Option<auto_launch::AutoLaunch>,
}

pub type Shared = Arc<Core>;

impl Core {
    pub fn new(
        model: Model,
        events: UnboundedSender<Event>,
        autostart: Option<auto_launch::AutoLaunch>,
    ) -> Shared {
        Arc::new(Self {
            model: Mutex::new(model),
            cache: Cache::default(),
            offline: Offline::default(),
            downloading: Mutex::default(),
            events,
            autostart,
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, Model> {
        self.model.lock().unwrap()
    }

    pub fn send(&self, event: Event) {
        // The receiver only closes while the app is quitting.
        let _ = self.events.unbounded_send(event);
    }

    pub fn update(&self) {
        self.send(Event::Changed);
    }

    pub fn recording(&self) -> bool {
        self.lock().history.seen.is_some()
    }

    fn login(&self) -> bool {
        self.autostart
            .as_ref()
            .is_some_and(|a| a.is_enabled().unwrap_or(false))
    }

    pub fn snapshot(&self) -> Snapshot {
        let login = self.login();
        let m = self.lock();
        let model_dir = m.root.as_ref().map(|p| p.join(embedding::DIRECTORY));
        Snapshot {
            items: m.history.items.iter().cloned().map(Arc::new).collect(),
            storage_available: m.root.is_some(),
            persistent: m.history.persistent(),
            mcp: m.history.mcp(),
            semantic: m.history.semantic(),
            installing: m.installing,
            ready: model_dir.as_deref().is_some_and(embedding::present),
            model_dir,
            model_url: embedding::model_page(),
            pending: m.history.pending_count().unwrap_or_default(),
            server: std::env::current_exe()
                .ok()
                .map(|path| {
                    path.with_file_name(format!("clipnest-mcp{}", std::env::consts::EXE_SUFFIX))
                })
                .filter(|p| p.is_file()),
            recording: m.history.seen.is_some(),
            remember: m.prefs.restore.is_some(),
            edit_after_capture: !m.prefs.quick_copy,
            editing: m.capture.draft().map(|d| d.id),
            login,
            cast: m.cast.status(),
            saved: m.saved.clone(),
            sound: m.prefs.sound,
            translation: m.translation.clone(),
            translators: translate::installed(m.root.as_ref()).to_vec(),
            online: m.online.enabled,
            service: m.online.ready().then(|| m.online.host()),
            notice: m.notice.clone(),
            conflict: m.conflict.clone(),
            demo: m.demo,
        }
    }

    /// Decodes an image for the preview pane. Runs on a background thread.
    pub fn preview(&self, id: u64) -> Option<image::RgbaImage> {
        let source = self.lock().find(id)?.content.clone();
        history::thumbnail(source.bytes(), 1000).map(|image| image.into_rgba8())
    }

    pub fn perform(self: &Arc<Self>, action: Action) -> Result<(), String> {
        match action {
            Action::Downloads => return open_external("https://clipnest.cattenbox.com/zh/"),
            Action::ModelSource => return open_external(embedding::model_page()),
            Action::ModelFolder => {
                let root = self.lock().root.clone().ok_or("本次会话无模型目录")?;
                return semantic::open_folder(&root);
            }
            Action::Translate(id) => {
                let text = self
                    .lock()
                    .find(id)
                    .and_then(|e| e.text.clone())
                    .filter(|text| !text.trim().is_empty())
                    .ok_or("没有可翻译的文字")?;
                self.translate_text(&text);
                return Ok(());
            }
            Action::Reverse => {
                self.translate_again(|t| t.direction = t.direction.reversed());
                return Ok(());
            }
            Action::Retry => {
                self.translate_again(|_| {});
                return Ok(());
            }
            Action::Offline => {
                self.translate_again(|t| t.online = false);
                return Ok(());
            }
            Action::DownloadTranslator => return self.download_model(),
            Action::TranslatorFolder => {
                let root = self.lock().root.clone().ok_or("本次会话无模型目录")?;
                let dir = translate::folder(&root);
                std::fs::create_dir_all(&dir).map_err(|_| "无法创建模型目录")?;
                return open_external(&dir);
            }
            Action::PlayCast | Action::RevealCast => {
                let saved = self.lock().saved.clone().ok_or("录屏已不在列表中")?;
                if !saved.path.is_file() {
                    return Err("录屏文件已移走或删除".into());
                }
                return if action == Action::PlayCast {
                    open_external(&saved.path)
                } else {
                    cast::reveal(&saved.path)
                };
            }
            Action::CastFolder => {
                let dir = cast::folder().ok_or("找不到视频文件夹")?;
                std::fs::create_dir_all(&dir).map_err(|_| "无法建立录屏文件夹")?;
                return open_external(&dir);
            }
            Action::Semantic(true) => return semantic::install(self),
            _ => {}
        }
        let mut m = self.lock();
        m.notice.clear();
        match action {
            Action::Toggle => m.toggle()?,
            Action::Edit(id) => m.edit_history(id)?,
            Action::CancelEdit(id) => m.cancel_edit(id)?,
            Action::EditAfterCapture(on) => {
                let prev = m.prefs.quick_copy;
                m.prefs.quick_copy = !on;
                if let Err(e) = m.save() {
                    m.prefs.quick_copy = prev;
                    return Err(e);
                }
            }
            Action::CloseTranslation => m.translation = None,
            Action::CopyTranslation => {
                let Some(Progress::Done(text)) = m.translation.as_ref().map(|t| &t.progress) else {
                    return Err("译文还没有准备好".into());
                };
                let content = Content::Text(text.clone());
                m.write(&content)?;
                m.translation = None;
                drop(m);
                self.send(Event::Hide);
                return Ok(());
            }
            Action::Online(on) => {
                if on && !m.online.ready() {
                    return Err("请先填写在线服务的地址、模型和密钥".into());
                }
                let mut online = m.online.clone();
                online.enabled = on;
                if !m.demo {
                    online.save(&m.online_path())?;
                }
                m.replace_online(online);
            }
            Action::SystemSound(on) | Action::Microphone(on) => {
                let prev = m.prefs.sound;
                if matches!(action, Action::SystemSound(_)) {
                    m.prefs.sound.system = on;
                } else {
                    m.prefs.sound.microphone = on;
                }
                if let Err(e) = m.save() {
                    m.prefs.sound = prev;
                    return Err(e);
                }
            }
            Action::Persist(on) => {
                if m.installing {
                    return Err("请等待模型加载".into());
                }
                let path = m
                    .root
                    .as_ref()
                    .ok_or("本次会话无法写入历史")?
                    .join(memory::FILE);
                m.history.persist(&path, on)?;
            }
            Action::Favorite(id, on) => m.history.favorite(id, on)?,
            Action::Mcp(on) => m.history.allow_mcp(on)?,
            Action::Share(id, on) => m.history.share(id, on)?,
            Action::Semantic(on) => m.history.allow_semantic(on)?,
            Action::Remember(on) => {
                let prev = m.prefs.restore;
                m.prefs.restore = on.then_some(m.history.seen.is_some());
                if let Err(e) = m.save() {
                    m.prefs.restore = prev;
                    return Err(e);
                }
            }
            Action::Login(on) => {
                if m.demo {
                    return Err("演示模式不会更改系统登录项".into());
                }
                let manager = self.autostart.as_ref().ok_or("当前系统不支持登录项设置")?;
                if on {
                    manager.enable()
                } else {
                    manager.disable()
                }
                .map_err(|e| format!("登录项设置失败：{e}"))?;
                if manager.is_enabled().ok() != Some(on) {
                    return Err("未确认登录项变更，请检查系统设置".into());
                }
            }
            Action::Clear => {
                m.history.clear()?;
                if m.history.seen.is_some() && !m.demo {
                    m.history.seen = Some(native::change())
                }
            }
            Action::Remove(id) => m.history.remove(id)?,
            Action::Copy(id) | Action::CopyText(id) => {
                let content = m
                    .find(id)
                    .and_then(|e| e.payload(matches!(action, Action::CopyText(_))))
                    .ok_or("条目已失效")?;
                m.write(&content)?;
                drop(m);
                self.send(Event::Hide);
                return Ok(());
            }
            Action::Dismiss => m.saved = None,
            Action::Translate(_)
            | Action::Reverse
            | Action::Retry
            | Action::Offline
            | Action::DownloadTranslator
            | Action::TranslatorFolder
            | Action::Downloads
            | Action::ModelSource
            | Action::ModelFolder
            | Action::PlayCast
            | Action::RevealCast
            | Action::CastFolder => {}
        }
        drop(m);
        self.update();
        Ok(())
    }

    /// Copies the finished edit. `None` keeps the original bytes.
    pub fn commit_edit(&self, id: u64, edited: Option<Vec<u8>>) -> Result<(), String> {
        if edited
            .as_ref()
            .is_some_and(|png| png.is_empty() || png.len() > history::BUDGET)
        {
            return Err("无法导出图片，请裁切后重试".into());
        }
        let mut m = self.lock();
        m.finish_edit(id, edited)?;
        let dismiss = !m.demo && m.notice.is_empty();
        drop(m);
        if dismiss {
            self.send(Event::Hide);
        }
        self.update();
        Ok(())
    }

    /// Reserves the capture slot. The caller hides the panel before `finish_capture`.
    pub fn begin_capture(&self) -> bool {
        let mut m = self.lock();
        match m.capture {
            Capture::Selecting => false,
            Capture::Editing(_) => {
                drop(m);
                self.send(Event::Show);
                false
            }
            Capture::Idle => {
                m.capture = Capture::Selecting;
                m.notice.clear();
                true
            }
        }
    }

    pub fn selecting(&self) -> bool {
        matches!(self.lock().capture, Capture::Selecting)
    }

    /// Takes the screenshot for the editor, or for a translation.
    pub fn finish_capture(self: &Arc<Self>, translating: bool) {
        let core = self.clone();
        thread::spawn(move || {
            let result = if core.lock().demo {
                Ok(Some(include_bytes!("../fixtures/sample.png").to_vec()))
            } else {
                thread::sleep(Duration::from_millis(100));
                native::capture()
            };
            let mut m = core.lock();
            m.capture = Capture::Idle;
            let result = match result {
                Ok(Some(png)) if translating => {
                    drop(m);
                    core.translate_shot(&png);
                    return;
                }
                other => other,
            };
            if let Err(e) = result.and_then(|shot| match shot {
                Some(data) => m.receive_shot(Content::Png(data)),
                None => Ok(()),
            }) {
                m.notice = e;
            }
            let reveal = m.capture.draft().is_some() || !m.notice.is_empty();
            drop(m);
            if reveal {
                core.send(Event::Show);
            }
            core.update();
        });
    }

    /// Entry IDs by semantic similarity. Runs on a background thread.
    pub fn ranked(&self, query: &Query) -> Result<Vec<u64>, String> {
        semantic::ranked(self, query)
    }

    pub fn source(&self, id: u64) -> Result<Arc<Content>, String> {
        editor::source(&self.lock(), id)
    }
}

pub fn open_external(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let program = "/usr/bin/open";
    #[cfg(windows)]
    let program = "explorer.exe";
    #[cfg(target_os = "linux")]
    let program = "xdg-open";
    let mut child = std::process::Command::new(program)
        .arg(target)
        .spawn()
        .map_err(|_| "无法打开，请检查系统默认程序")?;
    thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Starts clipboard polling and OCR.
pub fn workers(core: &Shared) {
    let app = core.clone();
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(450));
        let mut m = app.lock();
        if m.demo {
            continue;
        }
        let result = m.history.poll(native::change, native::read);
        match result {
            Ok(false) => continue,
            Err(e) => {
                m.notice = e;
                if m.history.seen.is_none() && m.prefs.restore.is_some() {
                    m.prefs.restore = Some(false);
                    let _ = m.save();
                }
            }
            Ok(true) => {}
        }
        drop(m);
        app.update()
    });
    // Only the active job retains a bitmap. Cleared jobs cannot recreate entries.
    let app = core.clone();
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(300));
        let next = app
            .lock()
            .history
            .items
            .iter()
            .find(|e| e.text.is_none())
            .map(|e| (e.id, e.content.clone()));
        if let Some((id, src)) = next {
            let result = native::ocr(src.bytes());
            let saved = app.lock().history.finish(id, result);
            if let Err(e) = &saved {
                app.lock().notice = e.clone();
            }
            if !matches!(saved, Ok(false)) {
                app.update()
            }
        }
    });
}

/// Sample data. Demo mode never touches the clipboard, screen, login items or disk.
pub fn demo() -> Result<Model, String> {
    let mut m = Model {
        demo: true,
        ..Default::default()
    };
    m.toggle()?;
    for line in [
        "https://example.org/design",
        "标题用苹方中黑，正文 16 pt",
        "明天 10:30 讨论配色方案",
        "松林手记 · 封面草案",
    ] {
        m.history.insert(Content::Text(line.into()), false)?;
    }
    m.history.insert(
        Content::Png(include_bytes!("../fixtures/sample.png").to_vec()),
        true,
    )?;
    Ok(m)
}

/// Restores saved preferences and, when enabled, the local history.
pub fn restore() -> Model {
    let mut m = Model {
        // The path Tauri derived from the app ID in earlier versions.
        path: dirs::config_dir()
            .unwrap_or_default()
            .join("local.clipnest.tauri")
            .join("startup.json"),
        ..Default::default()
    };
    match memory::home().and_then(|root| Ok((History::restore(&root.join(memory::FILE))?, root))) {
        Ok((history, root)) => {
            m.history = history;
            m.root = Some(root);
        }
        Err(_) => {
            m.notice = "本地历史读取失败。本次仅使用内存，请检查数据目录和 MCP 授权状态。".into()
        }
    }
    m.prefs = Preferences::load(&m.path);
    m.online = Online::load(&m.online_path());
    m.start();
    m
}
