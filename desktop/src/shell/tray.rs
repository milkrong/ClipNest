//! The menu bar or system tray icon.
use crate::state::Event;
use std::sync::Arc;
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

const MENU: [(&str, &str, Event); 4] = [
    ("open", "打开历史", Event::Show),
    ("shot", "选区截图", Event::Capture),
    ("toggle", "暂停 / 恢复记录", Event::Toggle),
    ("quit", "退出拾片", Event::Quit),
];

fn build(
    demo: bool,
    send: Arc<dyn Fn(Event) + Send + Sync>,
) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let menu = Menu::new();
    for (id, label, event) in MENU {
        let enabled = !(demo && event == Event::Capture);
        menu.append(&MenuItem::with_id(id, label, enabled, None))?;
    }
    let click = send.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if let Some((.., action)) = MENU.iter().find(|(id, ..)| event.id == *id) {
            send(*action);
        }
    })));
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            click(Event::Show);
        }
    }));
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false);
    // macOS tints template icons to match the menu bar.
    #[cfg(target_os = "macos")]
    let tray = tray.with_icon_templated(image(false));
    #[cfg(not(target_os = "macos"))]
    let tray = tray.with_icon(image(false));
    Ok(tray.build()?)
}

fn show_state(tray: &TrayIcon, recording: bool) {
    let _ = tray.set_tooltip(Some(if recording {
        "拾片 · 记录中"
    } else {
        "拾片 · 已暂停"
    }));
    #[cfg(target_os = "macos")]
    let _ = tray.set_icon_templated(Some(image(recording)));
    #[cfg(not(target_os = "macos"))]
    let _ = tray.set_icon(Some(image(recording)));
}

/// macOS and Windows deliver tray events through GPUI's own main loop.
#[cfg(not(target_os = "linux"))]
pub struct Tray(Option<TrayIcon>);

#[cfg(not(target_os = "linux"))]
impl Tray {
    pub fn new(demo: bool, send: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self(build(demo, Arc::new(send)).ok())
    }

    pub fn set_recording(&self, recording: bool) {
        if let Some(tray) = &self.0 {
            show_state(tray, recording);
        }
    }
}

/// The Linux tray and clipboard notifications need a GTK loop. GPUI does not
/// use GTK, so it runs on a thread of its own.
#[cfg(target_os = "linux")]
pub struct Tray;

#[cfg(target_os = "linux")]
thread_local! {
    static TRAY: std::cell::RefCell<Option<TrayIcon>> = const { std::cell::RefCell::new(None) };
}

#[cfg(target_os = "linux")]
impl Tray {
    pub fn new(demo: bool, send: impl Fn(Event) + Send + Sync + 'static) -> Self {
        let (ready, started) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let running = gtk::init().is_ok();
            if running && !demo {
                crate::native::init();
            }
            // Recording may start as soon as clipboard changes are counted.
            let _ = ready.send(());
            if running {
                TRAY.set(build(demo, Arc::new(send)).ok());
                gtk::main();
            }
        });
        let _ = started.recv();
        Self
    }

    pub fn set_recording(&self, recording: bool) {
        gtk::glib::MainContext::default().invoke(move || {
            TRAY.with_borrow(|tray| {
                if let Some(tray) = tray {
                    show_state(tray, recording);
                }
            });
        });
    }
}

fn image(on: bool) -> Icon {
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
    Icon::from_rgba(pixels, 32, 32).expect("the buffer matches its size")
}
