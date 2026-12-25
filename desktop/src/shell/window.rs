//! Showing, hiding and pinning the panel. GPUI can only open and close windows,
//! and closing one would drop its position and any unfinished edit.
use gpui_kit::Window;

pub use platform::{float, focused, hide, show};

/// Screen pixels per layout unit. macOS measures the screen in points.
pub fn density(window: &Window) -> f32 {
    if cfg!(target_os = "macos") {
        1.
    } else {
        window.scale_factor()
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::{
        connection::Connection,
        protocol::xproto::{
            AtomEnum, ConfigureWindowAux, ConnectionExt as _, EventMask, PropMode, StackMode,
            UnmapNotifyEvent, UNMAP_NOTIFY_EVENT,
        },
        rust_connection::{ReplyError, RustConnection},
        wrapper::ConnectionExt as _,
    };

    struct Display {
        connection: RustConnection,
        root: u32,
        state: u32,
        pinned: [u32; 3],
    }

    impl Display {
        fn connect() -> Option<Self> {
            let (connection, screen) = x11rb::connect(None).ok()?;
            let root = connection.setup().roots.get(screen)?.root;
            let atom = |name: &str| -> Result<u32, ReplyError> {
                Ok(connection
                    .intern_atom(false, name.as_bytes())?
                    .reply()?
                    .atom)
            };
            let state = atom("_NET_WM_STATE").ok()?;
            let pinned = [
                atom("_NET_WM_STATE_ABOVE").ok()?,
                atom("_NET_WM_STATE_SKIP_TASKBAR").ok()?,
                atom("_NET_WM_STATE_SKIP_PAGER").ok()?,
            ];
            Some(Self {
                connection,
                root,
                state,
                pinned,
            })
        }

        /// Window managers read this property when a window is mapped and
        /// clear it when one is withdrawn.
        fn map(&self, window: u32) -> Result<(), ReplyError> {
            self.connection
                .change_property32(
                    PropMode::REPLACE,
                    window,
                    self.state,
                    AtomEnum::ATOM,
                    &self.pinned,
                )?
                .check()?;
            self.connection.map_window(window)?.check()
        }

        fn withdraw(&self, window: u32) -> Result<(), ReplyError> {
            self.connection.unmap_window(window)?;
            // ICCCM 4.1.4: tells the window manager that this is not an iconify.
            let event = UnmapNotifyEvent {
                response_type: UNMAP_NOTIFY_EVENT,
                sequence: 0,
                event: self.root,
                window,
                from_configure: false,
            };
            let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
            self.connection
                .send_event(false, self.root, mask, event)?
                .check()
        }
    }

    thread_local! {
        static DISPLAY: Option<Display> = Display::connect();
    }

    fn with(window: &Window, run: impl FnOnce(&Display, u32) -> Result<(), ReplyError>) -> bool {
        let id = match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
            Ok(RawWindowHandle::Xcb(handle)) => handle.window.get(),
            _ => return false,
        };
        DISPLAY.with(|display| display.as_ref().is_some_and(|d| run(d, id).is_ok()))
    }

    /// Asks the X server. GPUI reports a window as inactive while the global
    /// shortcut that triggered this call still holds the keyboard.
    pub fn focused(window: &Window) -> bool {
        let mut focused = window.is_window_active();
        with(window, |display, id| {
            focused = display.connection.get_input_focus()?.reply()?.focus == id;
            Ok(())
        });
        focused
    }

    pub fn show(window: &mut Window) {
        with(window, |display, id| display.map(id));
        window.activate_window();
    }

    /// Shows a small window above the others without taking the keyboard.
    pub fn float(window: &mut Window, (x, y): (i32, i32)) {
        with(window, |display, id| {
            let place = ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .stack_mode(StackMode::ABOVE);
            display.connection.configure_window(id, &place)?.check()?;
            display.connection.map_window(id)?.check()
        });
    }

    pub fn hide(window: &mut Window) {
        if !with(window, |display, id| display.withdraw(id)) {
            // Wayland has no way to hide a window without closing it.
            window.minimize_window();
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use objc2::{rc::Retained, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSFloatingWindowLevel, NSScreen, NSView, NSWindow};
    use objc2_foundation::NSPoint;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    fn native(window: &Window) -> Option<Retained<NSWindow>> {
        let RawWindowHandle::AppKit(handle) = HasWindowHandle::window_handle(window).ok()?.as_raw()
        else {
            return None;
        };
        // SAFETY: GPUI owns this view for as long as `window` is borrowed.
        unsafe { handle.ns_view.cast::<NSView>().as_ref() }.window()
    }

    pub fn focused(window: &Window) -> bool {
        window.is_window_active()
    }

    pub fn show(window: &mut Window) {
        if let Some(main) = MainThreadMarker::new() {
            NSApplication::sharedApplication(main).unhide(None);
        }
        if let Some(native) = native(window) {
            native.setLevel(NSFloatingWindowLevel);
            native.makeKeyAndOrderFront(None);
        }
        window.activate_window();
    }

    /// Shows a small window above the others without taking the keyboard.
    pub fn float(window: &mut Window, (x, y): (i32, i32)) {
        let (Some(main), Some(native)) = (MainThreadMarker::new(), native(window)) else {
            return;
        };
        let Some(primary) = NSScreen::screens(main).firstObject() else {
            return;
        };
        // AppKit measures upwards from the bottom of the primary display.
        let top = primary.frame().size.height - f64::from(y);
        native.setFrameTopLeftPoint(NSPoint::new(f64::from(x), top));
        // Hiding the app returns the keyboard to the one being recorded.
        native.setCanHide(false);
        native.orderFrontRegardless();
    }

    pub fn hide(window: &mut Window) {
        if let Some(native) = native(window) {
            native.orderOut(None);
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::HWND,
        System::Com::{CoCreateInstance, CLSCTX_SERVER},
        UI::{
            Shell::{ITaskbarList, TaskbarList},
            WindowsAndMessaging::*,
        },
    };

    fn native(window: &Window) -> Option<HWND> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
            _ => None,
        }
    }

    pub fn focused(window: &Window) -> bool {
        window.is_window_active()
    }

    pub fn show(window: &mut Window) {
        if let Some(hwnd) = native(window) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE,
                );
                // Showing a window adds its taskbar button again.
                if let Ok(taskbar) =
                    CoCreateInstance::<_, ITaskbarList>(&TaskbarList, None, CLSCTX_SERVER)
                {
                    let _ = taskbar.HrInit();
                    let _ = taskbar.DeleteTab(hwnd);
                }
                let _ = SetForegroundWindow(hwnd);
            }
        }
        window.activate_window();
    }

    /// Shows a small window above the others without taking the keyboard.
    /// Recordings leave it out.
    pub fn float(window: &mut Window, (x, y): (i32, i32)) {
        if let Some(hwnd) = native(window) {
            unsafe {
                let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }

    pub fn hide(window: &mut Window) {
        if let Some(hwnd) = native(window) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}
