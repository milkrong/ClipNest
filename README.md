# ClipNest

ClipNest is a desktop screenshot and clipboard manager. Capture a region, annotate it, then find it later by typing a word you remember from it. You can copy the original image or just the text that ClipNest recognized.

**[Download the latest release](https://github.com/milkrong/ClipNest/releases/latest)** · macOS (Apple Silicon) · Windows (x64) · Linux (ARM64, X11 preview)

![Capture a Pine Notes screenshot, search for Pine, then copy the image or its text.](docs/workflow.svg)

[Desktop guide](desktop/README.md) · [Local storage and MCP](desktop/Memory.md) · [Actual app screenshot](desktop/Desktop.png) · [Original Swift app](docs/swift.md)

## Try the demo

**ClipNest Desktop 1.0.0** is a native Rust app built with [GPUI Kit](https://gpui-kit.com). The interface is currently in Simplified Chinese. These guides describe the controls in English.

Install [the prerequisites for your platform](desktop/README.md#requirements), including stable Rust 1.100 or later. Quit any running copy of ClipNest, then run these commands from a terminal.

```sh
git clone https://github.com/milkrong/ClipNest.git
cd ClipNest/desktop
cargo run --release --locked -- --demo
```

The demo uses sample clips and leaves your system clipboard alone. Search for **Pine** once the sample image has finished processing. The result shows both the screenshot and its recognized text. To use your own clipboard, quit from settings and run the last command again without `--demo`.

## Capture and reuse a clip

History starts paused. Select the play button to start collecting new clips. While paused, confirmed captures go to the clipboard only.

After a capture, [edit the image](desktop/README.md#edit-an-image) or press Enter to copy it immediately. Add arrows, shapes, strokes, or text. Crop the image or cover sensitive details before copying. Use the pencil button to edit an image from history.

| Action | macOS | Windows and Linux X11 |
| --- | --- | --- |
| Capture a region | Control + Option + A | Ctrl + Alt + A |
| Open history | Control + Option + V | Ctrl + Alt + V |
| [Translate text on the screen](desktop/README.md#translate-text-on-the-screen) | Control + Option + F | Ctrl + Alt + F |
| [Record the screen](desktop/README.md#record-the-screen) | Control + Option + R | Ctrl + Alt + R |
| Select a clip | ↑ / ↓ | ↑ / ↓ |
| Copy the selection | Return | Enter |
| Paste in the destination app | Command + V | Ctrl + V |

For editable text from an image, use the text action beside the green copy button. You can also star a clip to protect it from automatic eviction.

## What stays on your device

By default, ClipNest keeps up to **50 clips or 64 MiB** of original content in memory and clears them on quit. Pause before copying secrets. Clipboard privacy flags cannot identify every password or verification code.

Four optional settings are off by default.

- **Local history** saves clips, original images, recognized text, and favorites in an **unencrypted SQLite database**.
- **Semantic search** downloads a Chinese-language model of about 96 MB on first use. Indexing and search run locally. Plain keyword search works without the model.
- **Online translation** sends recognized text to a service you set up yourself. Offline translation downloads a model of about 45 MB per direction after asking, then runs locally.
- **Read-only MCP** lets a client search text you explicitly share. Each clip needs separate approval. Connected clients may forward results to external services.

See [how to grant and revoke access](desktop/Memory.md#share-a-clip) before connecting a client.

## Platform status

The macOS build has been tested on Apple Silicon. Windows x64 has passed automated tests on Windows Server 2025. Its desktop interactions still need testing on Windows 10 and 11. Linux support is experimental and targets X11. See the [build instructions](desktop/README.md#build-from-source) and [test results](desktop/README.md#verification).

The [original macOS app and design notes](docs/swift.md) are still available. Both editions use the same shortcuts, so run one at a time.
