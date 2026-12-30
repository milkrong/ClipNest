# 拾片 ClipNest 1.1.1-alpha.1 · 玻璃主窗测试版

macOS Apple 芯片版现在双击即可打开真正连接本地历史的玻璃主窗。文字、链接和图片历史、搜索、OCR 预览、复制与收藏复用同一个 Core；这份测试包不是固定假数据演示。

- 宽窗使用单行工具栏和透明原生标题栏，保留 macOS 窗口按钮。窄窗提供紧凑搜索和返回操作，最小窗口为 460 × 440。
- 图片预览保留原图颜色；放大可滚动，复制仍使用原始图片。正文和 OCR 支持拖选与选区复制，长文分段阅读，搜索仍覆盖全文。
- 提供深浅主题、减少透明度和减少动态的本次会话选项。应用内光影和折射使用应用生成的背景，不读取桌面，也不代表 Apple 原生桌面透明玻璃。
- 截图、录屏、翻译、编辑、完整设置、MCP、托盘和快捷键沿用现有实现；部分工具仍由原 GPUI 窗口承接。Windows x64 和 Linux ARM64 使用兼容的原 GPUI 主窗，本次不提供这些平台的默认玻璃渲染器。

## 下载与安装

| 系统 | 下载 | 打开方式 |
| --- | --- | --- |
| macOS 15.4+，Apple 芯片 | [macOS-arm64.zip](https://github.com/milkrong/ClipNest/releases/download/glass-1.1.1-alpha.1/ClipNest-Desktop-1.1.1-alpha.1-macOS-arm64.zip) | 解压后打开 `ClipNest Desktop.app`；保持应用完整，可自行移入应用程序目录 |
| Windows 10/11 x64 | [Windows-x64.zip](https://github.com/milkrong/ClipNest/releases/download/glass-1.1.1-alpha.1/ClipNest-Desktop-1.1.1-alpha.1-Windows-x64.zip) | 完整解压后运行 `clipnest.exe` |
| Linux ARM64，Debian/Ubuntu，X11 | [Linux-arm64.deb](https://github.com/milkrong/ClipNest/releases/download/glass-1.1.1-alpha.1/ClipNest-Desktop-1.1.1-alpha.1-Linux-arm64.deb) | 使用系统包管理器安装，例如 `sudo apt install ./ClipNest-Desktop-1.1.1-alpha.1-Linux-arm64.deb` |

每个包包含 MCP 助手。macOS 为本地 ad hoc 签名，未经 Apple 公证；Windows 未购买代码签名证书。系统可能阻止未知开发者应用，请先核对来源与校验和，通过系统提供的“仍要打开”流程决定是否运行，不要关闭系统安全保护。Linux 包的 Debian 版本为 `1.1.1~alpha.1`，源码和应用版本为 `1.1.1-alpha.1`。

下载 [SHA256SUMS.txt](https://github.com/milkrong/ClipNest/releases/download/glass-1.1.1-alpha.1/SHA256SUMS.txt) 后，在下载目录运行 `shasum -a 256 -c SHA256SUMS.txt`（macOS）或 `sha256sum --check SHA256SUMS.txt`（Linux）。只下载其中一个包时，仅核对它对应的行；其余文件缺失不代表已下载的包损坏。Windows 使用 `Get-FileHash -Algorithm SHA256 .\ClipNest-Desktop-1.1.1-alpha.1-Windows-x64.zip` 与对应行比较。

## 数据、权限与回退

先从托盘退出所有旧版，备份已有数据与偏好，再运行测试版。测试版沿用 `local.clipnest.tauri`，与正式版共用数据和偏好，不是隔离安装；不改数据格式。备份应覆盖 macOS 的 `~/Library/Application Support/local.clipnest.tauri/`、Windows 的 `%APPDATA%\local.clipnest.tauri\` 与 `%LOCALAPPDATA%\local.clipnest.tauri\`，或 Linux 的 `~/.config/local.clipnest.tauri/` 与 `$XDG_DATA_HOME/local.clipnest.tauri/`（通常为 `~/.local/share/local.clipnest.tauri/`）。退出后复制目录，不要把备份上传或分享。

采集、联网、共享、登录启动的默认值不变；已有偏好仍会恢复，原先启用的采集可能随启动恢复。截图与录屏仅在用户主动操作后使用原有系统权限，不会自动授予权限。快捷键冲突可从托盘操作。关闭主窗会收起应用，要完全退出请用设置或托盘的退出。

macOS 可在玻璃设置菜单选择“原版界面”；若渲染进程退出，会自动回到原界面。若需从启动恢复，先退出所有副本，在 Finder 右键应用选择“显示包内容”，打开 `Contents/Resources/Start Original UI.command`；也可在终端运行应用内的 `clipnest --legacy`。该开关只作用于这次启动。回退正式版时先退出测试版，再从 [Latest](https://github.com/milkrong/ClipNest/releases/latest) 安装；需要恢复备份时应在所有副本退出后操作。

## 已知限制

- 这是预发布测试版，不会替换 GitHub Latest 或正式版更新源。应用内“检查更新”仍仅手动查询正式版下载站，没有自动安装。
- macOS 交付验证使用隔离样例和无数据启动自检，未对真实用户剪贴板、历史、权限或跨应用粘贴进行验收。Windows/Linux 由 CI 构建及测试，尚未在实体桌面人工验收。
- 主题和减少动态/透明度仅在当前会话生效，不自动读取系统辅助功能偏好；部分完整设置、编辑和翻译窗口保留 GPUI。预览位图上限 960 像素，长文每段最多 12,000 字。
- Linux 需要 X11 和包管理器声明的依赖；Wayland 下部分快捷键与截图可能不可用。录屏另需 FFmpeg。

---

## English

The Apple Silicon macOS package opens the real glass history window on launch, using the existing Core for history, search, OCR, copying and favorites. A unified transparent native titlebar, compact narrow layout, original image colors, light/dark themes and session-only Reduce Transparency / Reduce Motion controls are included. Optical refraction uses app-generated content; this is not Apple desktop transparency. Adjacent tools retain GPUI. Windows x64 and Linux ARM64 retain the original GPUI window.

Use the platform downloads and SHA-256 checks above. Quit all copies and back up data/preferences first: this prerelease shares the stable app's identity and storage. Defaults and data formats are unchanged; existing capture preferences may resume. macOS is ad hoc signed and not notarized; Windows is unsigned. Linux uses Debian version `1.1.1~alpha.1`. macOS requires Apple Silicon and macOS 15.4+, Windows requires Windows 10/11 x64, and Linux requires ARM64 with X11 and the declared dependencies.

Choose the original UI from glass settings, or quit all copies and open `Contents/Resources/Start Original UI.command` inside the macOS bundle (`clipnest --legacy`). Renderer failure also restores the original window. Quit the test app before reinstalling stable from Latest. Closing the window hides the app; use Quit in settings or the tray to exit. No stable update feed or automatic installation is changed. Validation uses synthetic data; real clipboard/permissions and manual Windows/Linux desktop acceptance remain unverified.
