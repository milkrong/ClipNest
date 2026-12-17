#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use clipnest::{embedding, history, memory};
mod editor;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod native;
#[cfg(windows)]
#[path = "win.rs"]
mod native;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod native;
mod semantic;
mod updates;
use editor::Capture;
use history::{Content, Entry, History};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Mutex, thread, time::Duration};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[derive(Default, Serialize, Deserialize)]
struct Preferences {
    restore: Option<bool>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    quick_copy: bool,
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
struct Model {
    history: History,
    prefs: Preferences,
    path: PathBuf,
    root: Option<PathBuf>,
    installing: bool,
    demo: bool,
    capture: Capture,
    edit_id: u64,
    notice: String,
    conflict: String,
}
type Shared = Mutex<Model>;
impl Model {
    fn save(&self) -> Result<(), String> {
        if self.demo {
            Ok(())
        } else {
            self.prefs.save(&self.path)
        }
    }
    fn toggle(&mut self) -> Result<(), String> {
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
    fn write(&mut self, value: &Content) -> Result<(), String> {
        if self.demo {
            #[cfg(all(feature = "smoke", target_os = "macos", not(test)))]
            {
                assert!(native::write(value));
                assert_eq!(native::read().as_ref(), Some(value));
                println!("PASS: confirmed edit matches private pasteboard");
            }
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
    fn start(&mut self) {
        if self.prefs.restore == Some(true) {
            if let Err(e) = self.toggle() {
                self.notice = e
            }
        }
    }
}
#[derive(Serialize)]
struct Snapshot {
    items: Vec<Entry>,
    storage_available: bool,
    persistent: bool,
    mcp: bool,
    semantic: bool,
    installing: bool,
    ready: bool,
    model_dir: Option<PathBuf>,
    model_url: String,
    pending: usize,
    server: Option<PathBuf>,
    recording: bool,
    remember: bool,
    edit_after_capture: bool,
    editing: Option<editor::Draft>,
    login: bool,
    notice: String,
    conflict: String,
    mac: bool,
    demo: bool,
}
#[tauri::command]
fn snapshot(app: AppHandle) -> Snapshot {
    let state = app.state::<Shared>();
    let m = state.lock().unwrap();
    let model_dir = m.root.as_ref().map(|p| p.join(embedding::DIRECTORY));
    Snapshot {
        items: m.history.items.clone(),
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
        editing: m.capture.draft().cloned(),
        login: !m.demo && app.autolaunch().is_enabled().unwrap_or(false),
        notice: m.notice.clone(),
        conflict: m.conflict.clone(),
        mac: cfg!(target_os = "macos"),
        demo: m.demo,
    }
}
#[tauri::command]
async fn preview(app: AppHandle, id: u64) -> Result<String, String> {
    let src = app
        .state::<Shared>()
        .lock()
        .unwrap()
        .history
        .items
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.content.clone())
        .ok_or("条目已移除")?;
    history::preview(src.bytes(), 1000).ok_or("无法预览".into())
}
fn update(app: &AppHandle) {
    let _ = app.emit("changed", ());
}
fn icon(app: &AppHandle) {
    let recording = app.state::<Shared>().lock().unwrap().history.seen.is_some();
    if let Some(t) = app.tray_by_id("clipnest") {
        let _ = t.set_tooltip(Some(if recording {
            "拾片 · 记录中"
        } else {
            "拾片 · 已暂停"
        }));
        let _ = t.set_icon_templated(Some(tray_icon(recording)));
    }
}
fn tray_icon(on: bool) -> tauri::image::Image<'static> {
    let mut pixels = vec![0u8; 32 * 32 * 4];
    for y in 0i32..32 {
        for x in 0i32..32 {
            let dx = (x - 16).abs();
            let draw = [9, 16, 23].iter().any(|level| {
                dx <= 13
                    && (y - level).abs() * 2 + dx <= if *level == 9 && on { 14 } else { 15 }
                    && (*level == 9 && on
                        || (y >= *level || *level == 9) && (y - level).abs() * 2 + dx >= 10)
            });
            if draw {
                let p = ((y * 32 + x) * 4) as usize;
                pixels[p..p + 4].copy_from_slice(if cfg!(windows) {
                    &[26, 178, 153, 255]
                } else {
                    &[0, 0, 0, 255]
                });
            }
        }
    }
    tauri::image::Image::new_owned(pixels, 32, 32)
}
fn show(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.show();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        let _ = w.emit("opened", ());
    }
}
fn hide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}
fn panel(app: &AppHandle) {
    if matches!(
        app.state::<Shared>().lock().unwrap().capture,
        Capture::Selecting
    ) {
        return;
    }
    if app
        .get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
    {
        hide(app)
    } else {
        show(app)
    }
}
fn capture(app: &AppHandle) {
    let demo = {
        let state = app.state::<Shared>();
        let mut m = state.lock().unwrap();
        match m.capture {
            Capture::Selecting => return,
            Capture::Editing(_) => {
                drop(m);
                show(app);
                return;
            }
            Capture::Idle => {}
        }
        m.capture = Capture::Selecting;
        m.notice.clear();
        m.demo
    };
    if !demo {
        hide(app);
        #[cfg(target_os = "macos")]
        let _ = app.show();
    }
    let app = app.clone();
    thread::spawn(move || {
        let result = if demo {
            Ok(Some(include_bytes!("../fixtures/sample.png").to_vec()))
        } else {
            thread::sleep(Duration::from_millis(100));
            native::capture()
        };
        let state = app.state::<Shared>();
        let mut m = state.lock().unwrap();
        m.capture = Capture::Idle;
        if let Err(e) = result.and_then(|shot| match shot {
            Some(data) => m.receive_shot(Content::Png(data)),
            None => Ok(()),
        }) {
            m.notice = e;
        }
        let reveal = m.capture.draft().is_some() || !m.notice.is_empty();
        drop(m);
        if reveal {
            show(&app);
        }
        update(&app);
    });
}
fn open_external(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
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

#[tauri::command]
fn perform(app: AppHandle, op: String, id: Option<u64>, value: Option<bool>) -> Result<(), String> {
    match op.as_str() {
        "downloads" => return open_external("https://clipnest.cattenbox.com/zh/"),
        "model_source" => return open_external(embedding::model_page()),
        "model_folder" => {
            let state = app.state::<Shared>();
            let root = state
                .lock()
                .unwrap()
                .root
                .clone()
                .ok_or("本次会话无模型目录")?;
            return semantic::open_folder(&root);
        }
        "semantic" if value == Some(true) => return semantic::install(app),
        "hide" => {
            hide(&app);
            return Ok(());
        }
        "capture" => {
            capture(&app);
            return Ok(());
        }
        "quit" => {
            app.exit(0);
            return Ok(());
        }
        _ => {}
    }
    let state = app.state::<Shared>();
    let mut m = state.lock().unwrap();
    m.notice.clear();
    match op.as_str() {
        "toggle" => m.toggle()?,
        "edit" => m.edit_history(id.ok_or("缺少记录 ID")?)?,
        "cancel_edit" => m.cancel_edit(id.ok_or("缺少编辑编号")?)?,
        "edit_after_capture" => {
            let prev = m.prefs.quick_copy;
            m.prefs.quick_copy = !value.ok_or("缺少截图设置")?;
            if let Err(e) = m.save() {
                m.prefs.quick_copy = prev;
                return Err(e);
            }
        }
        "persist" => {
            if m.installing {
                return Err("请等待模型加载".into());
            }
            let path = m
                .root
                .as_ref()
                .ok_or("本次会话无法写入历史")?
                .join(memory::FILE);
            m.history.persist(&path, value.ok_or("缺少保存设置")?)?;
        }
        "favorite" => m
            .history
            .favorite(id.ok_or("缺少记录 ID")?, value.ok_or("缺少收藏状态")?)?,
        "mcp" => m.history.allow_mcp(value.ok_or("缺少 MCP 设置")?)?,
        "share" => m
            .history
            .share(id.ok_or("缺少记录 ID")?, value.ok_or("缺少授权状态")?)?,
        "semantic" if value == Some(false) => m.history.allow_semantic(false)?,
        "remember" => {
            let prev = m.prefs.restore;
            m.prefs.restore = value.filter(|v| *v).map(|_| m.history.seen.is_some());
            if let Err(e) = m.save() {
                m.prefs.restore = prev;
                return Err(e);
            }
        }
        "login" => {
            if m.demo {
                return Err("演示模式不会更改系统登录项".into());
            }
            let manager = app.autolaunch();
            let on = value.ok_or("缺少登录状态")?;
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
        "clear" => {
            m.history.clear()?;
            if m.history.seen.is_some() && !m.demo {
                m.history.seen = Some(native::change())
            }
        }
        "remove" => m.history.remove(id.ok_or("缺少记录 ID")?)?,
        "copy" | "ocr" => {
            let content = m
                .history
                .items
                .iter()
                .find(|e| Some(e.id) == id)
                .and_then(|e| e.payload(op == "ocr"))
                .ok_or("条目已失效")?;
            m.write(&content)?;
            drop(m);
            hide(&app);
            #[cfg(target_os = "macos")]
            let _ = app.hide();
            return Ok(());
        }
        "dismiss" => {}
        _ => return Err("未知操作".into()),
    }
    drop(m);
    icon(&app);
    update(&app);
    Ok(())
}

fn workers(app: AppHandle) {
    let a = app.clone();
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(450));
        let state = a.state::<Shared>();
        let mut m = state.lock().unwrap();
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
        icon(&a);
        update(&a)
    });
    // Only the active job retains a bitmap. Cleared jobs cannot recreate entries.
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(300));
        let state = app.state::<Shared>();
        let next = state
            .lock()
            .unwrap()
            .history
            .items
            .iter()
            .find(|e| e.text.is_none())
            .map(|e| (e.id, e.content.clone()));
        if let Some((id, src)) = next {
            let result = native::ocr(src.bytes());
            let saved = state.lock().unwrap().history.finish(id, result);
            if let Err(e) = &saved {
                state.lock().unwrap().notice = e.clone();
            }
            if !matches!(saved, Ok(false)) {
                update(&app)
            }
        }
    });
}
fn main() {
    let demo = std::env::args().any(|a| a == "--demo");
    let login = std::env::args().any(|a| a == "--login");
    let mut builder = tauri::Builder::default();
    if !demo {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)));
    }
    builder
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--login")
                .build(),
        )
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            snapshot,
            perform,
            preview,
            editor::edit_source,
            editor::commit_edit,
            updates::check_update,
            semantic::ranked
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let mut m = Model {
                demo,
                path: app.path().app_config_dir()?.join("startup.json"),
                ..Default::default()
            };
            #[cfg(target_os = "linux")]
            if !demo {
                native::init();
                if std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland") {
                    m.notice =
                        "Linux 预览版需要 X11，Wayland 下部分快捷键和截图可能不可用。".into();
                }
                if !std::path::Path::new("/usr/bin/xclip").exists() {
                    m.notice = "请安装 xclip 以启用剪贴板。".into();
                }
            }
            if demo {
                #[cfg(feature = "smoke")]
                {
                    m.root = std::env::var_os("CLIPNEST_SMOKE_DIR").map(PathBuf::from);
                }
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
            } else {
                match memory::home()
                    .and_then(|root| Ok((History::restore(&root.join(memory::FILE))?, root)))
                {
                    Ok((history, root)) => {
                        m.history = history;
                        m.root = Some(root);
                    }
                    Err(_) => {
                        m.notice =
                            "本地历史读取失败。本次仅使用内存，请检查数据目录和 MCP 授权状态。"
                                .into()
                    }
                }
                m.prefs = Preferences::load(&m.path);
                m.start();
            }
            app.manage(Mutex::new(m));
            app.manage(embedding::Cache::default());
            semantic::worker(app.handle().clone());
            for (key, shot) in [("Control+Alt+A", true), ("Control+Alt+V", false)] {
                if !demo
                    && app
                        .global_shortcut()
                        .on_shortcut(key, move |a, _, e| {
                            if e.state == ShortcutState::Pressed {
                                if shot {
                                    capture(a)
                                } else {
                                    panel(a)
                                }
                            }
                        })
                        .is_err()
                {
                    app.state::<Shared>()
                        .lock()
                        .unwrap()
                        .conflict
                        .push_str(&format!("{key} 已被占用，请从托盘操作。"))
                }
            }
            let open = MenuItem::with_id(app, "open", "打开历史", true, None::<&str>)?;
            let shot = MenuItem::with_id(app, "shot", "选区截图", !demo, None::<&str>)?;
            let toggle = MenuItem::with_id(app, "toggle", "暂停 / 恢复记录", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "退出拾片", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &shot, &toggle, &quit])?;
            TrayIconBuilder::with_id("clipnest")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .icon_templated(tray_icon(false))
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => show(app),
                    "shot" => capture(app),
                    "toggle" => {
                        if let Err(e) = perform(app.clone(), "toggle".into(), None, None) {
                            app.state::<Shared>().lock().unwrap().notice = e;
                            show(app)
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|t, e| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = e
                    {
                        show(t.app_handle())
                    }
                })
                .build(app)?;
            #[cfg(all(target_os = "macos", feature = "smoke"))]
            if demo {
                for sample in [
                    Content::Text("演示图文 · Pine".into()),
                    Content::Png(include_bytes!("../fixtures/sample.png").to_vec()),
                ] {
                    assert!(native::write(&sample));
                    assert_eq!(native::read(), Some(sample));
                }
                println!("PASS: Rust ↔ Swift isolated pasteboard (text, png)");
                let window = app.get_webview_window("main").unwrap();
                thread::spawn(move || {
                    thread::sleep(Duration::from_secs(2));
                    window
                        .with_webview(|webview| unsafe {
                            extern "C" {
                                fn cn_verify(ptr: *mut std::ffi::c_void);
                            }
                            cn_verify(webview.inner());
                        })
                        .unwrap();
                });
            }
            icon(app.handle());
            workers(app.handle().clone());
            if !login {
                show(app.handle())
            }
            Ok(())
        })
        .on_window_event(|w, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if w.state::<Shared>()
                    .lock()
                    .unwrap()
                    .capture
                    .draft()
                    .is_some()
                {
                    let _ = w.emit("close-editor", ());
                } else {
                    let _ = w.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("无法启动拾片");
}

#[cfg(test)]
mod tests;
