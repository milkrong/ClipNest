use std::{env, process::Command};
fn main() {
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        let out = env::var("OUT_DIR").unwrap();
        let arch = if env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "aarch64" {
            "arm64"
        } else {
            "x86_64"
        };
        let files = [
            "../Sources/ClipNest/Payload.swift",
            "../Sources/ClipNest/Capture.swift",
            "Native.swift",
            "Cast.swift",
        ];
        let testing = env::var_os("CARGO_FEATURE_SMOKE").is_some();
        for file in &files {
            println!("cargo:rerun-if-changed={file}");
        }
        let status = Command::new("swiftc")
            .args([
                "-parse-as-library",
                "-O",
                "-target",
                &format!("{arch}-apple-macosx15.4"),
                "-emit-library",
                "-static",
                "-module-name",
                "ClipBridge",
                "-o",
                &format!("{out}/libClipBridge.a"),
            ])
            .args(if testing {
                vec!["-D", "CN_SMOKE"]
            } else {
                Vec::new()
            })
            .args(files)
            .status()
            .unwrap();
        assert!(status.success());
        println!("cargo:rustc-link-search=native={out}");
        println!("cargo:rustc-link-lib=static=ClipBridge");
        let swift = Command::new("xcrun")
            .args(["--find", "swiftc"])
            .output()
            .unwrap()
            .stdout;
        let path = String::from_utf8(swift).unwrap();
        let root = std::path::Path::new(path.trim())
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        println!(
            "cargo:rustc-link-search=native={}/lib/swift/macosx",
            root.display()
        );
        println!("cargo:rustc-link-search=native=/usr/lib/swift");
        println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    }
    // GPUI embeds the application manifest. This adds the icon and version.
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=icons/icon.ico");
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("icons/icon.ico")
            .set("ProductName", "ClipNest Desktop")
            .set("FileDescription", "ClipNest Desktop");
        resource.compile().unwrap();
        // Windows N has no Media Foundation. The app must still start there.
        if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            for library in ["mfplat.dll", "mfreadwrite.dll"] {
                println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{library}");
            }
            println!("cargo:rustc-link-lib=delayimp");
        }
    }
}
