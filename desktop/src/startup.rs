//! Pure startup selection shared by the real entry point and data-free checks.
pub fn glass_selected(args: &[String]) -> bool {
    cfg!(feature = "glass")
        && !args.iter().any(|a| a == "--legacy")
        && (cfg!(all(feature = "glass-default", target_os = "macos"))
            || args.iter().any(|a| a == "--glass"))
}

pub fn report(args: &[String]) -> serde_json::Value {
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "renderer": if glass_selected(args) { "glass" } else { "gpui" },
        "glass_compiled": cfg!(feature = "glass"),
        "default_glass": cfg!(all(feature = "glass-default", target_os = "macos")),
        "demo": args.iter().any(|a| a == "--demo"),
        "entry": "clipnest",
        "persistent_state_initialized": false,
        "native_services_initialized": false
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| (*s).into()).collect()
    }

    #[test]
    fn launch_and_recovery_routes() {
        assert_eq!(
            glass_selected(&args(&[])),
            cfg!(all(feature = "glass-default", target_os = "macos"))
        );
        assert!(!glass_selected(&args(&["--legacy"])));
        assert!(!glass_selected(&args(&["--glass", "--legacy"])));
        assert_eq!(glass_selected(&args(&["--glass"])), cfg!(feature = "glass"));
        assert_eq!(
            glass_selected(&args(&["--demo"])),
            glass_selected(&args(&[]))
        );
    }
}
