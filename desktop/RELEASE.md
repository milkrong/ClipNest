ClipNest 1.1 adds screen recording and English–Chinese translation to the desktop app. The interface is in Simplified Chinese. Quit older copies before launching this version.

### Record a region or a full screen

Press **Control + Option + R** on macOS or **Ctrl + Alt + R** on Windows and Linux. Drag to select a region or click to record one screen. Press the shortcut again to finish. Open the MP4 from the panel or find it in the ClipNest folder in Videos.

- Microphone and system audio are off by default. Enable either or both in settings.
- On macOS, allow screen recording and, if needed, microphone access. Windows N editions need the Media Feature Pack. Linux recording requires X11 and FFmpeg.

### Translate text on the screen

Press **Control + Option + F** on macOS or **Ctrl + Alt + F** on Windows and Linux. Select text on screen and press Enter to copy the translation. You can also translate an item from history.

- Offline translation asks before downloading a model (about 45 MB per direction). Recognition and translation then run on the device.
- Online translation is optional. It sends recognized text to the service you configure. Service credentials are stored unencrypted in `translate.json`.

### Known limits

Hardware audio devices and multi-display setups have limited hands-on coverage. Linux needs a Vulkan or OpenGL driver. Please [report issues](https://github.com/milkrong/ClipNest/issues) with your operating system and display setup.

### Downloads

| Platform | Asset | Installation |
| --- | --- | --- |
| macOS 15.4+ on Apple Silicon | `macOS-arm64.zip` | Extract the archive and move ClipNest Desktop.app to Applications. The app is ad hoc signed and has not been notarized by Apple. |
| Windows 10/11 x64 | `Windows-x64.zip` | Extract the entire folder and run clipnest.exe. Keep the helper alongside it. The build is unsigned. |
| Linux ARM64, X11 preview | `Linux-arm64.deb` | Install the local package with apt on Debian 13 ARM64. Wayland is unsupported. |

Download the file whose name ends in the indicated suffix. Compare its SHA-256 digest with the entry in `SHA256SUMS.txt`. The source archives are for building from source.

### First run

- Quit older copies first. Use **Control + Option + A** to capture a region and **Control + Option + V** to open history on macOS. On Windows and Linux, use **Ctrl + Alt + A** and **Ctrl + Alt + V**.
- Clipboard history starts paused on a fresh install. Local history, semantic search, and MCP access are opt-in. Local history uses an **unencrypted** SQLite database.
- The optional Chinese semantic search model downloads separately (about 96 MB). MCP exposes only text from clips you explicitly approve. Clients may send results to external services.

[Desktop guide](https://github.com/milkrong/ClipNest/tree/v1.1.0/desktop) · [Privacy and MCP setup](https://github.com/milkrong/ClipNest/blob/v1.1.0/desktop/Memory.md)
