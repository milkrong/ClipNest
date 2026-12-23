//! One running copy per user. Later launches ask it to show the panel.
use interprocess::local_socket::{prelude::*, GenericNamespaced, ListenerOptions, Name, Stream};
use std::{
    io::{Read, Write},
    thread,
    time::Duration,
};

const SHOW: &[u8] = b"show";

fn name() -> std::io::Result<Name<'static>> {
    let user = std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default();
    format!("local.clipnest.tauri.{user}.instance").to_ns_name::<GenericNamespaced>()
}

/// Returns true after another running copy accepted the request.
pub fn notify() -> bool {
    let Ok(mut stream) = name().and_then(Stream::connect) else {
        return false;
    };
    // This process was just started by the user, so it may pass the right to
    // take the foreground on to the running copy.
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
        AllowSetForegroundWindow(ASFW_ANY);
    }
    stream.write_all(SHOW).is_ok()
}

/// Listens for later launches until the process exits.
pub fn listen(show: impl Fn() + Send + 'static) {
    let Ok(listener) = name().and_then(|name| {
        ListenerOptions::new()
            .name(name)
            .try_overwrite(true)
            .create_sync()
    }) else {
        return;
    };
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            let mut request = Vec::new();
            if stream.take(16).read_to_end(&mut request).is_ok() && request == SHOW {
                show();
            }
        }
    });
}
