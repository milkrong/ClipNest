ClipNest combines region capture, local OCR, and searchable clipboard history. This release includes the desktop app and the read-only MCP helper. The interface is in Simplified Chinese.

### A native app

ClipNest 1.0 replaces the Tauri and web interface with native views built on [GPUI Kit](https://gpui-kit.com). The layout, shortcuts, and settings stay the same.

- The app no longer needs WebView2 on Windows or WebKitGTK on Linux.
- Finished edits keep the color profile of the original image, so wide-gamut screenshots keep their colors when you copy them.
- Text labels, shapes, and crops look the same in the editor and in the copied PNG.

### Upgrading from 0.5

- Quit the old version before you start this one. Both use the same shortcuts and data.
- Saved history, favorites, MCP permissions, preferences, and the login item carry over.
- On Windows, extract the new folder to the same place. `WebView2Loader.dll` from the old folder is no longer used.

### Known limits

- The packages passed automated tests on all three platforms. The new interface has had little hands-on use on macOS and Windows. Please [report problems](https://github.com/milkrong/ClipNest/issues) with the tray, shortcuts, capture, or input methods.
- Linux needs a working Vulkan or OpenGL driver. With Fcitx, the candidate list appears at the lower left of the window.
- macOS may ask for screen recording permission again.

### Downloads

| Platform | Asset | Installation |
| --- | --- | --- |
| macOS 15.4+ on Apple Silicon | `macOS-arm64.zip` | Extract the archive and move ClipNest Desktop.app to Applications. The app is ad hoc signed and has not been notarized by Apple. |
| Windows 10/11 x64 | `Windows-x64.zip` | Extract the entire folder and run clipnest.exe. Keep the helper alongside it. The build is unsigned. |
| Linux ARM64, X11 preview | `Linux-arm64.deb` | Install the local package with apt on Debian 13 ARM64. Wayland is unsupported. |

Download the file whose name ends in the indicated suffix. Compare its SHA-256 digest with the entry in `SHA256SUMS.txt`. The source archives are for building from source.

### First run

- Quit older copies first. Use **Control + Option + A** to capture a region and **Control + Option + V** to open history on macOS. On Windows and Linux, use **Ctrl + Alt + A** and **Ctrl + Alt + V**.
- Recording starts paused on a fresh install. Local history, semantic search, and MCP access are opt-in. Local history uses an **unencrypted** SQLite database.
- The optional Chinese semantic search model downloads separately (about 96 MB). MCP exposes only text from clips you explicitly approve. Clients may send results to external services.

[Desktop guide](https://github.com/milkrong/ClipNest/tree/main/desktop) · [Privacy and MCP setup](https://github.com/milkrong/ClipNest/blob/main/desktop/Memory.md)
