# ClipNest for macOS 0.2.0

This is the original Swift menu bar app. The current [ClipNest Desktop](../desktop/README.md) adds Windows and experimental Linux support, persistent history, semantic search, and a read-only MCP server. Both editions register the same shortcuts. Quit one before opening the other.

[History panel](../Panel.png) · [Startup settings](../Startup.png) · [Design notes](#design-notes)

## Build and run

Use an Apple Silicon Mac running macOS 15.4 or later with Xcode and the macOS 15.4 SDK or later. From the repository root, run the following commands.

```sh
swift build
swift test
scripts/bundle.sh
```

The script creates `dist/ClipNest.app` with a local ad hoc signature. The bundle is for local testing and has not been notarized. Move it to a fixed location such as `~/Applications` before enabling launch at login.

## Try a capture

1. Open ClipNest. Look for the stacked icon in the menu bar. Recording starts paused. Start recording from the panel and allow clipboard access if macOS asks.
2. Type **Pine Notes** in a blank document. Press **Control + Option + A** and drag around the text. Release to copy the capture. Press Esc or right-click to cancel. For a first capture, allow [screen recording](https://support.apple.com/guide/mac-help/control-access-screen-system-audio-recording-mchld6aa7d23/mac) in System Settings under Privacy &amp; Security. If you need to restart ClipNest, check that recording is on afterward.
3. Copy another line of text. Press **Control + Option + V** and search for `Pine`. Vision reads the screenshot on the Mac. While it works, use the screenshot filter and thumbnail to find the original.
4. Select a result with the arrow keys. Press Return or double-click to copy the original. Use the text action to copy recognized text instead. After the panel hides, press **Command + V** in an app that supports the content type.

The control at the top pauses recording. While paused, you can still copy a new screenshot or reuse existing clips. The trash icon removes the selected clip. The overflow menu lets you clear all history after confirmation or quit. Esc hides the panel. The menu bar icon also works when another app uses the same shortcut.

## Startup settings

Open the panel with Control + Option + V and select the gear. Both settings are independent and off by default.

- **Launch at login** uses the [macOS login item service](https://developer.apple.com/documentation/servicemanagement/smappservice/mainapp). A login launch shows the menu bar icon without opening the panel. The switch reflects the state reported by macOS. If approval is pending, open Login Items in System Settings to approve or cancel the request. If macOS does not recognize the item, add the installed app manually under Open at Login. You can remove it there too.
- **Remember recording state** saves whether recording is active or paused. Turning it off leaves the current session alone and starts the next one paused. When enabled, quitting with recording active means ClipNest will collect new copies on the next launch, including at login. This preference stores a Boolean. Clips and OCR results stay in memory.

## Privacy and limits

- The Swift app keeps up to 50 clips or 64 MiB of original content in memory until quit. Thumbnails, OCR text, and decoding caches use additional space. It writes no history file and uses no network service. Clipboard writes use `currentHostOnly`.
- Recording skips existing clipboard contents on start or resume. It checks for changes roughly every 450 ms, so rapid copies can be missed. It accepts a single text or image item and skips files, multiple items, and certain transient or confidential formats. Pause before copying passwords or one-time codes. Clearing history leaves the system clipboard, Spotlight, and other tools' copies intact.
- Plain text is limited to 1 MiB. PNG, TIFF, and JPEG inputs are limited to 24 megapixels and 64 MiB. Images are copied back as PNG. Vision recognizes Simplified Chinese and English and can make mistakes.
- A region must fit on a single display. Capture happens after the mouse is released and the overlay disappears, so moving content can change. ClipNest uses manual paste and does not request Accessibility permission to simulate keystrokes.

## Design notes

The first use case was writing a bug report or design review. You capture an error, copy a URL, then need the original image again. A word in the message may be easier to remember than the shape of the screenshot. This led to a single panel for screenshots, clipboard images, and text, with separate actions for copying the image and its words.

The comparison below draws on public product documentation reviewed on December 15, 2026. The workflow assumptions have not been validated through interviews or usage statistics.

| Reference | Workflow observed | Decision for the first version |
| --- | --- | --- |
| [macOS screenshots](https://support.apple.com/en-us/102646) and [Spotlight clipboard history](https://support.apple.com/guide/mac-help/search-your-clipboard-history-mchl40d5b86b/mac) | Capture a region to the clipboard and retrieve previous copies through Spotlight. | Copy each region immediately and give history its own shortcut. |
| [CleanShot X](https://cleanshot.com/features) | Use a floating control to copy, save, or annotate captures and browse previous shots. | Focus on region capture and copying. Leave scrolling capture, editing, and cloud sharing out of scope. |
| [Maccy](https://maccy.app/) | Search locally with the keyboard and select with Return. | Keep keyboard navigation and make the recording state visible. |
| [Raycast](https://manual.raycast.com/clipboard-history) | Filter by type, search text in images, and paste into the active app. | Add a screenshots-only filter and keep paste under the user's control. |

Questions for future testing include how often people retrieve the right image after several copies, how long they wait for OCR, and whether manual paste interrupts their work.

## Verification

The Swift package defines an executable target, `ClipNest`, and a test target, `ClipNestTests`. After building the bundle, quit other instances and run the smoke test in a scratch directory so it does not replace the checked-in screenshots.

```sh
binary="$PWD/dist/ClipNest.app/Contents/MacOS/ClipNest"
(cd "$(mktemp -d)" && "$binary" --smoke)
```

- Debug and release builds, Info.plist validation, signature checks, and 12 tests passed. Coverage included pause and resume, clearing, privacy markers, deduplication, capacity, image input, capture while paused, coordinates, and AppKit text and image objects.
- The bundled smoke test registered both shortcuts and used a separate pasteboard with a generated sample. It verified simulated selection and cancellation, OCR of “Pine,” arrow-key navigation, copying text and images with Return, settings, and Esc. It generated `Panel.png` and `Startup.png`. The initial 10-second timeout was too short. The release smoke test allows 40 seconds.
- An isolated preferences domain covered state restoration and skipping existing clipboard contents. A simulated login service covered registration errors, pending approval, revocation, and login-event handling. The installed app reported no registered login item during a read-only check.
- The tests did not capture a real desktop, read a personal clipboard, change login items, or log out of macOS. Permission prompts, physical shortcuts, multi-display capture, cross-app focus and paste, and startup after a real login still need manual verification.
