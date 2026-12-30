//! The menu bar or system tray icon.
use crate::state::Event;
use std::sync::Arc;
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

const CAST: &str = "cast";
const MENU: [(&str, &str, Event); 6] = [
    ("open", "打开历史", Event::Show),
    ("shot", "选区截图", Event::Capture),
    ("translate", "截图翻译", Event::Translate),
    (CAST, "录屏", Event::Cast),
    ("toggle", "暂停 / 恢复记录", Event::Toggle),
    ("quit", "退出拾片", Event::Quit),
];

/// What the icon, its tooltip and the menu show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub recording: bool,
    pub casting: bool,
}

struct Parts {
    icon: TrayIcon,
    cast: MenuItem,
    demo: bool,
}

fn build(
    demo: bool,
    send: Arc<dyn Fn(Event) + Send + Sync>,
) -> Result<Parts, Box<dyn std::error::Error>> {
    let menu = Menu::new();
    let mut cast = None;
    for (id, label, event) in MENU {
        let enabled = !(demo
            && matches!(
                event,
                Event::Capture | Event::Translate | Event::Cast | Event::Toggle
            ));
        let label = if demo && event == Event::Toggle {
            "隔离演示 · 未读取剪贴板"
        } else {
            label
        };
        let item = MenuItem::with_id(id, label, enabled, None);
        menu.append(&item)?;
        if id == CAST {
            cast = Some(item);
        }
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
    let tray = tray.with_icon_templated(image(State::default()));
    #[cfg(not(target_os = "macos"))]
    let tray = tray.with_icon(image(State::default()));
    Ok(Parts {
        icon: tray.build()?,
        cast: cast.expect("the menu has this item"),
        demo,
    })
}

fn show_state(tray: &Parts, state: State) {
    let state = if tray.demo { State::default() } else { state };
    let _ = tray.icon.set_tooltip(Some(if tray.demo {
        "拾片 · 隔离演示（未读取系统剪贴板）"
    } else if state.casting {
        "拾片 · 正在录屏"
    } else if state.recording {
        "拾片 · 记录中"
    } else {
        "拾片 · 已暂停"
    }));
    tray.cast.set_text(if state.casting {
        "停止录屏"
    } else {
        "录屏"
    });
    #[cfg(target_os = "macos")]
    let _ = tray.icon.set_icon_templated(Some(image(state)));
    #[cfg(not(target_os = "macos"))]
    let _ = tray.icon.set_icon(Some(image(state)));
}

/// macOS and Windows deliver tray events through GPUI's own main loop.
#[cfg(not(target_os = "linux"))]
pub struct Tray(Option<Parts>);

#[cfg(not(target_os = "linux"))]
impl Tray {
    pub fn new(demo: bool, send: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self(build(demo, Arc::new(send)).ok())
    }

    pub fn show(&self, state: State) {
        if let Some(tray) = &self.0 {
            show_state(tray, state);
        }
    }
}

/// The Linux tray and clipboard notifications need a GTK loop. GPUI does not
/// use GTK, so it runs on a thread of its own.
#[cfg(target_os = "linux")]
pub struct Tray;

#[cfg(target_os = "linux")]
thread_local! {
    static TRAY: std::cell::RefCell<Option<Parts>> = const { std::cell::RefCell::new(None) };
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

    pub fn show(&self, state: State) {
        gtk::glib::MainContext::default().invoke(move || {
            TRAY.with_borrow(|tray| {
                if let Some(tray) = tray {
                    show_state(tray, state);
                }
            });
        });
    }
}

fn image(state: State) -> Icon {
    let on = state.recording;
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
            // A dot in the corner, set off by a clear ring. macOS tints it too.
            let dot = (x - 24).pow(2) + (y - 24).pow(2);
            let p = ((y * 32 + x) * 4) as usize;
            if state.casting && dot <= 81 {
                if dot <= 49 {
                    pixels[p..p + 4].copy_from_slice(&[224, 49, 49, 255]);
                }
            } else if draw {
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
