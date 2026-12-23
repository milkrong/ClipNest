//! Desktop integration that GPUI does not provide.
pub mod instance;
pub mod tray;
pub mod window;

/// The name earlier versions registered, so an existing login item keeps working.
const LOGIN_ITEM: &str = "ClipNest Desktop";

pub fn autostart() -> Option<auto_launch::AutoLaunch> {
    let path = std::env::current_exe().ok()?;
    let mut builder = auto_launch::AutoLaunchBuilder::new();
    builder
        .set_app_name(LOGIN_ITEM)
        .set_app_path(&path.display().to_string())
        .set_args(&["--login"]);
    #[cfg(target_os = "macos")]
    builder.set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent);
    builder.build().ok()
}
