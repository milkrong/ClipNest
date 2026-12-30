//! Fixed-isolation app entry. It never calls the production desktop entry,
//! restore, platform workers, tray, hotkeys, or an IPC renderer child.
// Core modules intentionally retain production operations for code sharing;
// the preview dispatcher exposes only its explicit in-memory allowlist.
#[allow(dead_code)]
mod cast;
#[allow(dead_code)]
mod editor;
#[allow(dead_code)]
mod glass;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
#[allow(dead_code)]
mod native;
#[cfg(windows)]
#[path = "win.rs"]
#[allow(dead_code)]
mod native;
#[cfg(target_os = "linux")]
#[path = "linux.rs"]
#[allow(dead_code)]
mod native;
#[allow(dead_code)]
mod search;
#[allow(dead_code)]
mod semantic;
#[allow(dead_code)]
mod state;
#[allow(dead_code)]
mod translate;

fn main() {
    if let Err(error) = glass::run_preview() {
        eprintln!("隔离演示无法启动：{error}");
        std::process::exit(1);
    }
}
