# ClipNest Desktop 1.1.0

[Project overview](../README.md) · [Build from source](#build-from-source) · [Storage, semantic search, and MCP](Memory.md) · [Screenshot with sample data](Desktop.png)

[rust-glass native UI preview](Glass.md): build with `--features glass`, then run `clipnest --glass --demo` with isolated sample data. The original GPUI entry remains the default.

[1.1.1-alpha.1 glass prerelease changes and installation](RELEASE-glass-alpha.1.md): the macOS candidate is explicitly built with `glass-default` and opens real history on double-click. Ordinary builds and the Windows/Linux candidates retain GPUI; `--legacy` restores the original entry.

ClipNest combines region capture, clipboard history, and optical character recognition (OCR) in a panel that opens with a keyboard shortcut. Type to filter the list on the left. The preview on the right shows the selected item and any text recognized in an image.

The panel opens at 600 × 370 and can shrink to 460 × 300. It currently uses Simplified Chinese. This guide identifies controls by position and icon.

## Using the panel

1. **Start recording.** Press the play button in the empty panel or at the bottom left. ClipNest skips whatever is already on the clipboard. Use the pause button before copying passwords or verification codes.
2. **Capture a region.** Use the shortcut below or the capture button beside the search field. Drag to select a region. The editor opens by default. Mark up the image or press Enter to copy it unchanged. Recording adds the confirmed image to history. Press Esc to cancel.
3. **Find it again.** Open history and type a word from the screenshot. OCR runs locally in the background. While it works, you can find images by thumbnail or dimensions. The five tabs show all items, text, images (including screenshots), screenshots only, and favorites.
4. **Reuse it.** Press Enter or double-click a result to copy the original. For editable text from an image, choose the button immediately left of the green copy button. Return to the destination app and paste. Pasting an image requires a destination that accepts images.

| Action | macOS | Windows or Linux X11 |
| --- | --- | --- |
| Capture a region | Control + Option + A | Ctrl + Alt + A |
| Toggle history | Control + Option + V | Ctrl + Alt + V |
| Translate text on the screen | Control + Option + F | Ctrl + Alt + F |
| Start or stop a screen recording | Control + Option + R | Ctrl + Alt + R |
| Move through results | ↑ / ↓ | ↑ / ↓ |
| Copy the selected item | Return | Enter |
| Paste in another app | Command + V | Ctrl + V |

Esc clears a search, backs out of settings, or hides the panel. Closing the window keeps ClipNest running. The menu bar or system tray icon opens history, and its menu offers capture, translation, screen recording, pause or resume, and quit. Some Linux desktops show only the menu. Use the menu if another app owns a shortcut.

### Edit an image

Capture a new region or select an image in history and click the pencil in the bottom bar. The demo capture button opens a sample image. The demo keeps your system clipboard unchanged.

- Drag to draw an arrow, rectangle, ellipse, or freehand line. Choose a color and stroke size in the second row.
- Choose the T icon and click the image. Type a label and click the image again to adjust its position. Press Enter to place it.
- Drag with the dashed square tool to cover private details with an opaque block.
- Drag with the crop tool to select the area to keep. Check the pixel dimensions and press Enter to apply. Esc cancels the pending selection.
- Use the plus and minus buttons to zoom. Click the percentage to fit the image to the panel. Zoom affects only the preview.
- Use Command + Z on macOS or Ctrl + Z elsewhere to undo. Hold Shift with the same shortcut to redo.

Click the green button to copy the finished PNG. When recording is on, edits to a history image create a separate clip under the usual history limits. The new clip gets its own OCR result. Markup is flattened when you finish.

**Privacy.** Canceling a new capture discards the draft. Only the confirmed image reaches the clipboard and history. Editing a previous clip leaves that original and any existing MCP permission in place. Redacting the copy does not revoke access to the original.

### Translate text on the screen

Press the translation shortcut or choose the languages button beside the capture button, then select the text. ClipNest recognizes it on your device and shows the original beside the translation. Press Enter to copy the translation. The screenshot is not kept. To translate a clip, select it in history and choose the languages icon in the preview.

ClipNest translates English to Chinese and Chinese to English. It picks the direction from the text. Use the button at the bottom left to switch.

- **Offline by default.** Each direction needs a model of about 45 MB. ClipNest asks before downloading it. After that, translation works without a network. The model leaves memory about a minute after its last use. It suits menus, messages, and everyday paragraphs. Expect mistakes in technical terms.
- **Online if you choose.** In settings, expand **在线翻译服务** and enter the address, model, and key of a service compatible with the OpenAI chat API. Then turn on **使用在线翻译**. ClipNest sends the recognized text to that service, never the screenshot. Your provider may charge for it. The page always shows which engine is in use. If the service fails, you choose whether to try again or to translate offline.

The service settings, including the key, are stored **unencrypted** in `translate.json` beside your preferences. On macOS and Linux only your user account can read the file.

The offline engine is [fxtranslate](https://crates.io/crates/fxtranslate) with [Firefox translation models](https://github.com/mozilla/translations). Both are licensed under the [Mozilla Public License 2.0](https://www.mozilla.org/MPL/2.0/).

### Record the screen

Press the recording shortcut or choose the camera button beside the capture button. Drag to record a region, or click to record the whole screen under the pointer. Press Esc or right-click to cancel. A small bar shows the elapsed time. Choose **停止** on the bar, press the shortcut again, or use the tray menu to finish. On Linux the bar stays hidden when a recording fills the screen, because it would appear in the picture. Use the shortcut or the tray menu there.

- Recordings are MP4 files (H.264 at 30 frames per second, with AAC sound) in the `ClipNest` folder inside your videos folder. They never enter the clipboard history, and ClipNest never uploads or deletes them. The panel offers to play the last one or show it in its folder.
- System sound and the microphone are off by default. Turn each on in settings. With both on, they are mixed into one track.
- If ClipNest stops unexpectedly on Linux, the picture (`.画面.mkv`) and each sound (`.mka`) stay in the folder as separate playable files.

| Platform | How it records | Limits |
| --- | --- | --- |
| macOS 15.4 or later | ScreenCaptureKit. The control bar and other ClipNest windows are left out. | Needs the screen recording permission, and the microphone permission when that switch is on. |
| Windows 10 or 11 | GDI, WASAPI, and Media Foundation, which are part of Windows. N editions need the Media Feature Pack. | Protected video appears black. Large screens use more processor time. |
| Linux X11 | FFmpeg with `x11grab` and PulseAudio or PipeWire. Install FFmpeg first. | Native Wayland windows cannot be recorded. |

### Settings

Open the gear in the top right. The switches appear in this order.

| Switch | Effect |
| --- | --- |
| Launch at login | Starts ClipNest in the menu bar or system tray with the panel hidden. Check the setting again after moving the app. |
| Remember recording state | Restores the last active or paused state. If recording was active when you quit, new copies will be collected on the next launch. |
| Open editor after capture | Enabled by default. Turn it off to copy new captures immediately. You can still edit images in history. |
| Online translation | Off by default. Available once a service is set up. Sends recognized text to that service. |
| Record system sound | Off by default. Adds what the computer plays to screen recordings. |
| Record the microphone | Off by default. The system may ask for permission on first use. |
| Save history locally | Writes existing and future clips, including original images, to an **unencrypted** SQLite database. |
| Local semantic search | Appears after local storage is enabled. Downloads BAAI/bge-small-zh-v1.5 (about 96 MB) on first use. Expand **模型与离线安装** for the [offline instructions](Memory.md#files-and-offline-setup). |
| Read-only MCP | Appears after local storage is enabled. Lets clients read text from individually approved clips. |

Only the editor switch starts enabled. The app keeps the existing desktop app ID, `local.clipnest.tauri`, and your startup preferences. It does not import preferences from the [Swift edition](../docs/swift.md).

Use the star to favorite an item and the trash icon to remove it. The red action in settings clears all history after confirmation, including favorites and shared clips. See [storage and revocation](Memory.md#what-happens-to-your-data) for the effects of each switch.

### Check for updates

In settings, find the current version and click **检查更新**. Only this action requests the stable version from [the download site](https://clipnest.cattenbox.com/version.json). The request includes no clipboard contents or search queries. If an update is available, click **前往下载** to open the download page. Download and install it manually.

### Limits and privacy

- History holds up to 50 clips or 64 MiB of original data, whichever comes first. Thumbnails, OCR text, and processing buffers use additional memory. The limit per text clip is 1 MiB. Images are limited to 24 megapixels.
- ClipNest checks for clipboard changes about every 450 ms. Several quick copies may appear as a single change. It skips some content marked as confidential or transient. Ordinary text may still contain secrets.
- OCR runs on your device. Translation does too unless you turn on an online service. ClipNest does not sync your clipboard to a cloud service or simulate keystrokes to paste. An MCP client may send shared results to a remote model.
- Clearing history leaves the system clipboard and other apps' copies intact. A running OCR job may retain a temporary image until it finishes. Late results cannot restore removed clips.

## Requirements

Use stable Rust 1.100 or later and the native build tools for your operating system. Clone the entire repository. The macOS build shares Swift sources with the original app.

| Platform | Build and runtime requirements |
| --- | --- |
| macOS | Apple Silicon with macOS 15.4 or later and Xcode with the macOS 15.4 SDK or later. Allow screen recording when prompted for the first capture. |
| Windows | Windows 10 or 11 x64, MSVC build tools, Windows SDK, and CMake. Install the OCR language packs you need. |
| Linux preview | X11 with a working Vulkan or OpenGL driver. Software rendering through Mesa also works. Building needs Clang, CMake, and the GTK 3, AppIndicator, Fontconfig, Wayland, X11-xcb, xkbcommon-x11, libxdo, and OpenSSL development packages. Install xclip, maim, Tesseract, and English and Simplified Chinese language data. Screen recording also needs FFmpeg. Install a Chinese font such as `fonts-wqy-microhei` for the interface and Chinese labels. Under Wayland, the app uses XWayland when it is available. Some shortcuts and capture may not work there. |

## Build from source

Run these commands from the repository root. Quit other ClipNest instances first, including the Swift edition, to avoid shortcut conflicts.

```sh
cd desktop
cargo build --release --locked --bins
```

The output directory is `desktop/target/release/`. The desktop app is `clipnest` and the read-only MCP server is `clipnest-mcp`. On Windows, both have the `.exe` extension.

- **Try sample data** with `./target/release/clipnest --demo` from `desktop/`. In PowerShell, use `.\target\release\clipnest.exe --demo`. Demo mode disables real capture, clipboard access, login changes, and persistent storage.
- **Run normally** by omitting `--demo`. On macOS, use the app bundle for login and permission testing.
- **Develop** with `cargo run -- --demo` from `desktop/`. Add `--features driver` to [script the window](https://gpui-kit.com/docs/driver).

### Packaging

[Download prebuilt packages](https://github.com/milkrong/ClipNest/releases/latest) or follow the [maintainer guide](../docs/releases.md) to publish a new version with GitHub Actions.

| Target | Steps from `desktop/` |
| --- | --- |
| macOS | Run `./scripts/package-mac.sh` to build and sign a local app bundle with its MCP helper. The ZIP appears in the repository's top-level `dist/` directory. The ad hoc signature is for local testing. The app is not notarized. |
| Windows | After building both binaries, run `python scripts/release.py windows target/release ../dist` with Python 3.11 or newer. Keep `clipnest.exe` and `clipnest-mcp.exe` together in a fixed directory. Start `clipnest.exe`. |
| Debian | Build both binaries on the target architecture, then run `./scripts/package-linux.sh target/release/clipnest ../dist`. The package installs both binaries in `/usr/bin/`. |

## Tests

Run the standard checks from `desktop/`. The interface tests drive the real panel in a headless window with sample data, so they need no display.

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

See [model and MCP tests](Memory.md#testing) for optional tests with a real model and a packaged server.

**Offline translation test.** This downloads both models (about 90 MB) into a temporary folder.

```sh
cargo test --locked downloads_and_translates -- --ignored
```

**macOS pasteboard test.** The `smoke` feature gives the Swift bridge a private pasteboard, so the test never touches yours. Do not distribute builds with this feature.

```sh
cargo test --locked --features smoke pasteboard_roundtrip -- --ignored
```

**Linux clipboard test.** Run this only in a dedicated test container with Xvfb. It writes synthetic text and images to the virtual display's clipboard.

```sh
CLIPNEST_TEST_XVFB=1 xvfb-run -a cargo test x11_roundtrip -- --ignored
```

## Source map

| Location | Responsibility |
| --- | --- |
| [Panel](src/ui/panel.rs), [settings](src/ui/settings.rs), and [image editor](src/ui/editor.rs) | GPUI Kit views, keyboard navigation, and on-demand previews. They read snapshots and request actions. |
| [Annotations](src/edit.rs) and [drawing](src/raster.rs) | Undo history and the shared renderer behind the preview and the exported PNG. |
| [Entry point](src/main.rs) and [shell](src/shell/) | Shortcuts, single-instance behavior, tray, login item, and showing, hiding, or pinning the window. |
| [State](src/state.rs) and [history](src/history.rs) | Recording, capture, preferences, deduplication, limits, and background OCR. |
| [Translation](src/translate/) and [its page](src/ui/translate.rs) | Text cleanup, the offline engine, the optional online service, and [verified downloads](src/download.rs). |
| [Screen recording](src/cast/) and [its bar](src/ui/bar.rs) | Region selection, one recorder per platform, the sound mixer, and the floating control. macOS records in [Cast.swift](Cast.swift). |
| [Storage](src/memory.rs), [model](src/embedding.rs), and [server](src/bin/clipnest-mcp.rs) | Local persistence, vector search, and read-only access to shared text. |
| [macOS](src/mac.rs) and [Swift bridge](Native.swift) | Pasteboard, capture, and Vision OCR. The build script links the shared Swift capture and image code. |
| [Windows](src/win.rs) | Win32 selection overlay, GDI capture after confirmation, arboard, and Windows OCR. |
| [Linux](src/linux.rs) | GTK clipboard events, xclip for UTF-8 text and PNG images, maim for capture, and Tesseract for OCR. |

## Verification

### Screen translation (1.1.0)

Checked on December 25, 2026. On Ubuntu 24.04 x64 under Xvfb, a real window was driven through capture, recognition, the model download, both directions, copying, and an online service simulated on the same machine, including its failure. Hosted macOS 26 and Windows Server 2025 machines recognized the same picture, downloaded the models, and translated it. No real online service was tried. Selecting text by hand on macOS and Windows is still unverified.

### Screen recording (1.1.0)

Checked on December 25, 2026 with synthetic pictures and sounds.

- **Linux.** A real window was driven on Ubuntu 24.04 x64 under Xvfb with virtual PulseAudio devices: dragging a region, clicking a whole screen on one or two monitors, the floating bar, canceling, very short recordings, a missing sound service, quitting while recording, and killing the app. Picture and sound stayed within about 40 ms. An app that plays with a buffer of about two seconds can lose up to 0.7 s of its sound at the start.
- **Windows Server 2025 x64.** An automated test recorded the real desktop of a hosted machine, silently and with a virtual sound device, and the files were checked. Region selection, the bar, and the tray were not tried by hand.
- **macOS 26 on Apple Silicon.** The same automated test recorded the real desktop of a hosted machine, silently and with a system sound track. Region selection, the bar, and permission prompts were not tried by hand.

Still unverified: real sound hardware, high-density displays, native Wayland sessions, and the tray menu.

### Desktop 1.0.0

Checked on December 23, 2026 with synthetic data on Ubuntu 24.04 x64 under Xvfb with software rendering. The unit and interface tests passed. A real window was driven through recording, search, copying text and images, region capture, editing, tray menu, global shortcuts, the second launch, the close button, semantic search with a fresh model download, and Chinese Pinyin input with Fcitx 5. It opened a history, favorites, preferences, and login item created by the Tauri build.

The release workflow also built and tested the packages on macOS ARM64, Windows Server 2025 x64, and Ubuntu 24.04 ARM64. Real desktop use on macOS and Windows is still unverified, including the tray, shortcuts, capture, input methods, and pinning. Fcitx candidates appear at the lower left of the window instead of following the caret.

The results below describe earlier versions built with Tauri and React.

### Desktop 0.5.0

The macOS WebView test uses a sample image and a separate pasteboard. It verifies the full-resolution PNG after zoom, crop, undo, redo, drawing, text placement, and opaque masking. It also covers cancellation, paused recording, history edits, and immediate copy mode.

### Desktop 0.4.0

Tests on December 15, 2026 used synthetic data. No personal clipboard contents or real desktop captures were collected.

The [release workflow](https://github.com/milkrong/ClipNest/actions/runs/49562627685) built and tested all three packages. Each [public download](https://github.com/milkrong/ClipNest/releases/tag/v0.4.0) matched its SHA-256 checksum. Checks on the downloaded files covered the macOS signature and MCP semantic search, the Windows ZIP and x64 binaries, and installation and demo startup on Debian 13 ARM64 under Xvfb.

| Platform | Verified | Remaining limits |
| --- | --- | --- |
| macOS ARM64 | Five frontend tests, 13 Rust tests, a separate model download and integrity test, formatting, and Clippy passed. WebView tests covered OCR, minimum window size, favorites, sharing, revocation, semantic search, and clearing storage. The database held zero clips and passed an integrity check after storage was turned off. The extracted app passed signature verification. | First-time Vision initialization took longer than the original test timeout. The app has no notarization. |
| MCP on macOS | The packaged server passed a stdio test of all five tools. The same connection could find an approved clip and lost access after revocation. | The test used a protocol client. Cursor, Codex, and Claude were not connected during testing. |
| Linux ARM64 | 13 tests passed in an offline Debian 13 container, including Xvfb clipboard, Tesseract, and MCP process tests. The installed Debian binaries matched the build outputs. | The virtual desktop reported AppIndicator and session bus warnings. Physical tray behavior remains unverified. |
| Windows x64 | The native MSVC build passed five frontend tests and 12 Rust tests on Windows Server 2025, including the MCP stdio test. The earlier cross-build also passed architecture, DLL import, and ZIP checks. | Unsigned. Interactive capture, clipboard, and tray behavior on Windows 10 and 11 remain unverified. |

### Desktop 0.3.0

The earlier version passed seven shared Rust tests, three frontend tests, and 12 Swift regression tests. The macOS smoke build verified text and PNG round trips, OCR, navigation, pause, settings, and clearing. The Windows GNU build used LLVM-MinGW and passed separate MSVC checks. The Debian build passed installation and an isolated X11 test. Physical shortcut activation, real screen permissions, focus restoration, cross-app paste, and login after a fresh session were outside those tests.
