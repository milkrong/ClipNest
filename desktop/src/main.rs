#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod cast;
mod edit;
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
mod raster;
mod search;
mod semantic;
mod shell;
mod state;
#[cfg(test)]
mod tests;
mod translate;
mod ui;
mod updates;

use futures_channel::mpsc::{unbounded, UnboundedReceiver};
use futures_util::StreamExt;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use gpui_kit::{
    point, px, size, ActivationPolicy, AnyWindowHandle, App, AppContext as _, AsyncApp, Bounds,
    Entity, QuitMode, TitlebarOptions, WindowBounds, WindowDecorations, WindowKind, WindowOptions,
};
use shell::{
    instance,
    tray::{self, Tray},
    window,
};
use state::{Action, Core, Event, Model, Shared};
use ui::{Bar, Panel};

const SHORTCUTS: [(&str, Event); 4] = [
    ("Control+Alt+A", Event::Capture),
    ("Control+Alt+V", Event::Panel),
    ("Control+Alt+F", Event::Translate),
    ("Control+Alt+R", Event::Cast),
];

fn main() {
    let demo = std::env::args().any(|a| a == "--demo");
    let login = std::env::args().any(|a| a == "--login");
    if !demo && instance::notify() {
        return;
    }
    #[cfg(target_os = "linux")]
    let wayland = prefer_x11();
    let model = if demo {
        state::demo().expect("the bundled sample is valid")
    } else {
        #[allow(unused_mut)]
        let mut model = state::restore();
        #[cfg(target_os = "linux")]
        check_desktop(&mut model, wayland);
        model
    };
    gpui_kit::application()
        .with_assets(ui::Icons)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            cx.set_activation_policy(ActivationPolicy::Accessory);
            gpui_kit::init(cx);
            ui::init(cx);
            start(model, login, cx);
        });
}

/// Hiding, pinning, capture and the clipboard need X11. A Wayland session
/// usually offers it through XWayland. Returns whether the session is Wayland.
#[cfg(target_os = "linux")]
fn prefer_x11() -> bool {
    let set = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    let wayland =
        set("WAYLAND_DISPLAY") || std::env::var("XDG_SESSION_TYPE").as_deref() == Ok("wayland");
    if set("DISPLAY") {
        // No other thread has started yet.
        std::env::remove_var("WAYLAND_DISPLAY");
        std::env::set_var("GDK_BACKEND", "x11");
    }
    wayland
}

#[cfg(target_os = "linux")]
fn check_desktop(model: &mut Model, wayland: bool) {
    if wayland {
        model.notice = "Linux 预览版需要 X11，Wayland 下部分快捷键和截图可能不可用。".into();
    }
    if !std::path::Path::new("/usr/bin/xclip").exists() {
        model.notice = "请安装 xclip 以启用剪贴板。".into();
    }
}

/// The parts that live as long as the app. Owned by its event loop.
struct Shell {
    core: Shared,
    window: AnyWindowHandle,
    panel: Entity<Panel>,
    tray: Tray,
    /// The control shown while the screen is recorded.
    bar: Option<AnyWindowHandle>,
    visible: bool,
    _shortcuts: Option<GlobalHotKeyManager>,
}

fn start(mut model: Model, login: bool, cx: &mut App) {
    let demo = model.demo;
    let (events, inbox) = unbounded();
    let sender = events.clone();
    // Linux starts counting clipboard changes with the tray, so it comes first.
    let tray = Tray::new(demo, move |event| {
        let _ = sender.unbounded_send(event);
    });
    let shortcuts = (!demo)
        .then(|| {
            let sender = events.clone();
            register(&mut model.conflict, move |event| {
                let _ = sender.unbounded_send(event);
            })
        })
        .flatten();
    if !demo {
        let sender = events.clone();
        instance::listen(move || {
            let _ = sender.unbounded_send(Event::Show);
        });
    }
    let autostart = (!demo).then(shell::autostart).flatten();
    let core = Core::new(model, events, autostart);
    semantic::worker(&core);
    state::workers(&core);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(600.), px(370.)), cx)),
        window_min_size: Some(size(px(460.), px(300.))),
        titlebar: Some(TitlebarOptions {
            title: Some("拾片 · ClipNest".into()),
            ..Default::default()
        }),
        window_decorations: Some(WindowDecorations::Server),
        app_id: Some("clipnest".into()),
        show: false,
        focus: false,
        ..Default::default()
    };
    let view = core.clone();
    let opening = gpui_kit::open_window(options, cx, move |window, cx| {
        let panel = cx.new(|cx| Panel::new(view, window, cx));
        let closing = panel.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let _ = closing.update(cx, |panel, cx| panel.close(window, cx));
            false
        });
        panel
    });
    cx.spawn(async move |cx| {
        let (window, panel) = match opening.await {
            Ok(opened) => opened,
            Err(e) => {
                eprintln!("无法启动拾片：{e:#}");
                cx.update(|cx| cx.quit());
                return;
            }
        };
        let mut shell = Shell {
            core,
            window,
            panel,
            tray,
            bar: None,
            visible: false,
            _shortcuts: shortcuts,
        };
        shell.handle(Event::Changed, cx);
        if !login {
            shell.handle(Event::Show, cx);
        }
        shell.run(inbox, cx).await;
    })
    .detach();
}

fn register(
    conflict: &mut String,
    send: impl Fn(Event) + Send + Sync + 'static,
) -> Option<GlobalHotKeyManager> {
    let manager = GlobalHotKeyManager::new().ok();
    let mut active = Vec::new();
    for (keys, event) in SHORTCUTS {
        let key: global_hotkey::hotkey::HotKey = keys.parse().expect("shortcuts are valid");
        match manager.as_ref().map(|m| m.register(key)) {
            Some(Ok(())) => active.push((key.id(), event)),
            _ => conflict.push_str(&format!("{keys} 已被占用，请从托盘操作。")),
        }
    }
    GlobalHotKeyEvent::set_event_handler(Some(move |pressed: GlobalHotKeyEvent| {
        if pressed.state == HotKeyState::Pressed {
            if let Some((_, event)) = active.iter().find(|(id, _)| *id == pressed.id) {
                send(*event);
            }
        }
    }));
    manager
}

impl Shell {
    async fn run(&mut self, mut inbox: UnboundedReceiver<Event>, cx: &mut AsyncApp) {
        while let Some(event) = inbox.next().await {
            self.handle(event, cx);
            self.sync_bar(cx).await;
        }
    }

    /// Opens or closes the recording control to match the state.
    async fn sync_bar(&mut self, cx: &mut AsyncApp) {
        let status = self.core.lock().cast.status();
        let target = match (status, self.bar) {
            (cast::Status::Running { target, .. }, None) => target,
            (cast::Status::Idle, Some(bar)) => {
                self.bar = None;
                let _ = bar.update(cx, |_, window, _| window.remove_window());
                return;
            }
            _ => return,
        };
        if !self.visible {
            // The selection may have left this app in front of the one to record.
            cx.update(|cx| cx.hide());
        }
        let scale = self
            .window
            .update(cx, |_, window, _| window::density(window))
            .unwrap_or(1.);
        let (width, height) = Bar::SIZE;
        let pixels = |length: f32| (length * scale).ceil() as u32;
        let size_on_screen = (pixels(width), pixels(height));
        let Some(place) = cast::beside(
            &target,
            size_on_screen,
            pixels(10.) as i32,
            cast::HIDES_OWN_WINDOWS,
        ) else {
            // It would appear in the picture. The tray and the shortcut still stop it.
            return;
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(place.0 as f32 / scale), px(place.1 as f32 / scale)),
                size(px(width), px(height)),
            ))),
            titlebar: None,
            kind: WindowKind::PopUp,
            is_resizable: false,
            is_minimizable: false,
            app_id: Some("clipnest".into()),
            show: false,
            focus: false,
            ..Default::default()
        };
        let core = self.core.clone();
        let opening = cx.update(|cx| {
            gpui_kit::open_window(options, cx, move |_, cx| cx.new(|cx| Bar::new(core, cx)))
        });
        if let Ok((bar, _)) = opening.await {
            let _ = bar.update(cx, |_, window, _| window::float(window, place));
            self.bar = Some(bar);
        }
    }

    fn handle(&mut self, event: Event, cx: &mut AsyncApp) {
        match event {
            Event::Changed => {
                self.tray.show(tray::State {
                    recording: self.core.recording(),
                    casting: self.core.lock().cast.status() != cast::Status::Idle,
                });
                let panel = self.panel.clone();
                let _ = self.window.update(cx, |_, window, cx| {
                    panel.update(cx, |panel, cx| panel.reload(window, cx))
                });
            }
            Event::Show => {
                self.visible = true;
                let panel = self.panel.clone();
                let _ = self.window.update(cx, |_, window, cx| {
                    window::show(window);
                    cx.activate(true);
                    panel.update(cx, |panel, cx| panel.opened(window, cx));
                });
            }
            Event::Hide => {
                self.hide(cx);
                // Returns the keyboard to the previous app on macOS.
                cx.update(|cx| cx.hide());
            }
            Event::Panel => {
                if self.core.selecting() {
                    return;
                }
                let focused = self
                    .window
                    .update(cx, |_, window, _| window::focused(window))
                    .unwrap_or(false);
                self.handle(
                    if self.visible && focused {
                        Event::Hide
                    } else {
                        Event::Show
                    },
                    cx,
                );
            }
            Event::Capture | Event::Translate => {
                if !self.core.begin_capture() {
                    return;
                }
                if !self.core.lock().demo {
                    // The selection overlay belongs to this app, which stays visible.
                    self.hide(cx);
                }
                self.core.finish_capture(event == Event::Translate);
            }
            Event::Cast => {
                if self.core.begin_cast() {
                    self.hide(cx);
                    self.core.run_cast();
                }
            }
            Event::Toggle => {
                if let Err(e) = self.core.perform(Action::Toggle) {
                    self.core.lock().notice = e;
                    self.handle(Event::Show, cx);
                }
            }
            Event::Quit => {
                if !self.core.quit_after_cast() {
                    cx.update(|cx| cx.quit());
                }
            }
        }
    }

    fn hide(&mut self, cx: &mut AsyncApp) {
        self.visible = false;
        let _ = self.window.update(cx, |_, window, _| window::hide(window));
    }
}
