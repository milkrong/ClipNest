ClipNest combines region capture, local OCR, and searchable clipboard history. This release includes the desktop app and the read-only MCP helper. The interface is in Simplified Chinese.

### Screenshot editor

- Mark a region with arrows, rectangles, ellipses, freehand strokes, text, or opaque blocks. Crop the result and undo or redo changes before copying.
- Press Enter to copy an unchanged capture. Disable the third switch in settings to skip the editor on future captures.
- Use the pencil button to edit images in history. When recording is on, ClipNest stores the finished image separately and runs OCR again. The original retains its existing permissions.

### Semantic search setup

- Settings now shows the model name and the exact files required. Expand **模型与离线安装** below the semantic search switch to open the pinned model page or the model folder on your device.
- If setup fails, ClipNest identifies the affected file and distinguishes download, verification and write errors.
- For offline installation, copy `config.json`, `tokenizer.json` and `model.safetensors` from [BAAI/bge-small-zh-v1.5 at revision 7999e1d](https://huggingface.co/BAAI/bge-small-zh-v1.5/tree/7999e1d3359715c523056ef9478215996d62a620) directly into that folder. Turn on semantic search again. ClipNest reuses verified files. Leave local history enabled to keep your saved clips.

### Check for updates

In settings, click **检查更新** to check for a newer stable version. If one is available, click **前往下载** to open the download page. ClipNest does not install updates automatically.

### Downloads

| Platform | Asset | Installation |
| --- | --- | --- |
| macOS 15.4+ on Apple Silicon | `macOS-arm64.zip` | Extract the archive and move ClipNest Desktop.app to Applications. The app is ad hoc signed and has not been notarized by Apple. |
| Windows 10/11 x64 | `Windows-x64.zip` | Extract the entire folder and run clipnest.exe. Keep the helper and WebView2Loader.dll alongside it. Requires WebView2 Runtime. The build is unsigned. |
| Linux ARM64, X11 preview | `Linux-arm64.deb` | Install the local package with apt on Debian 13 ARM64. Wayland is unsupported. |

Download the file whose name ends in the indicated suffix. Compare its SHA-256 digest with the entry in `SHA256SUMS.txt`. The source archives are for building from source.

### First run

- Quit older copies first. Use **Control + Option + A** to capture a region and **Control + Option + V** to open history on macOS. On Windows and Linux, use **Ctrl + Alt + A** and **Ctrl + Alt + V**.
- Recording starts paused on a fresh install. Local history, semantic search, and MCP access are opt-in. Local history uses an **unencrypted** SQLite database.
- The optional Chinese semantic search model downloads separately (about 96 MB). MCP exposes only text from clips you explicitly approve. Clients may send results to external services.

[Desktop guide](https://github.com/milkrong/ClipNest/tree/main/desktop) · [Privacy and MCP setup](https://github.com/milkrong/ClipNest/blob/main/desktop/Memory.md)
