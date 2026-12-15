# 拾片 ClipNest Desktop 0.4.0

同一个 React 面板和 Rust 历史模块，分别接入 macOS、Windows 与 Linux X11。移动端不在范围内。桌面版沿用 0.3 的应用标识 `local.clipnest.tauri` 和启动偏好，不自动迁移 Swift 版设置。原版 Swift 工程仍可单独运行。

![模拟数据下的拾片窗口](Desktop.png)

紧凑面板默认 600 × 370，最小 460 × 300。打开即可搜索，左侧单行浏览历史，右侧预览。点左下角「记录中」暂停，选中图片后可在右下角选择「复制文字」或「复制原图」。快捷键说明收在设置里。

## 0.4.0 新功能

[本地历史、中文语义检索和 MCP 配置指南](Memory.md) 包含模拟试用步骤、客户端配置和撤权说明。三项均默认关闭，需自行开启。启用本地保存后，历史在退出后保留，数据库未加密。开启 MCP 仍需逐条确认共享文字。

## 试用

先退出旧版，避免争用快捷键。默认仅保存本次会话的历史。新版首次启动默认暂停记录，点「开启记录」后只接收新内容。设置里的「登录时自动启动」和「记住上次记录状态」各自独立，均需主动开启。开启状态记忆后，如果退出前正在记录，下一次登录启动时也会自动记录新内容。

| 系统 | 运行条件 | 截图 | 历史 |
| --- | --- | --- | --- |
| macOS | Apple Silicon，15.4 或更新版本。解压打开 ClipNest Desktop.app，截图需单独授权屏幕录制 | ⌃⌥A | ⌃⌥V |
| Windows | Windows 10/11 x64，安装 WebView2 Runtime。将整个压缩包解压到固定目录，保持 clipnest.exe、clipnest-mcp.exe 与 WebView2Loader.dll 同目录 | Ctrl+Alt+A | Ctrl+Alt+V |
| Linux 预览 | Debian 13 ARM64，X11 桌面、WebKitGTK 4.1、AppIndicator、xclip、maim、Tesseract 及中英语言包。Wayland 暂未支持 | Ctrl+Alt+A | Ctrl+Alt+V |

1. 框选后自动复制原图，Esc 取消。暂停时截图只复制。截图或系统剪贴板中的图片会在本机异步识别；识别完成前可按缩略图、类型或尺寸找回。
2. 关键词同时搜索普通文字和识别结果。「图片」包括截图。↑↓ 选择，回车或双击复制，回到目标窗口按 ⌘V 或 Ctrl+V。也可以点「复制文字」取出图片文字。系统 OCR 语言包或识别能力不同会影响结果。
3. 关闭窗口后常驻。点击菜单栏或托盘图标重新打开，右键菜单提供暂停、截图与退出。Linux 桌面可能只显示菜单。设置内可确认清空。单条记录点垃圾桶移除。
4. 使用 `--demo` 参数启动可查看内置模拟数据。该模式不读取或写入系统剪贴板，不更改登录项，禁用真实截图。使用前请退出已经运行的同版本实例。

## 数据边界

- 纯文本与 PNG 形式的图像默认仅保留在运行内存。原始内容合计上限 64 MiB、最多 50 条。缩略图、预览、OCR 文字及处理缓存另计。单条文本上限 1 MiB，图片不超过 2400 万像素。超限内容可能被跳过。每 450 毫秒检查一次变化，快速连复制可能漏掉中间内容。
- 不上传剪贴板或识别结果，无云同步和自动模拟粘贴。应用配置目录的 startup.json 只保存是否需要恢复开启或暂停。自启动使用当前用户登录项机制，更新或移动安装目录后应重新检查。
- 各平台按可见的保密标记尽量过滤。普通文本中的密码和验证码无法可靠识别，复制前请暂停。清空历史不会清空系统剪贴板、其他程序的记录或正在执行的识别任务占用的临时内存。已移除条目不会因迟到的识别结果恢复。

## 工程结构

- `src/` 实现 React、TypeScript 面板和键盘操作。原图保留在 Rust 侧，面板仅按需请求预览，复制时使用原始内容。
- `src-tauri/src/history.rs` 负责记录开关、去重、容量控制、变更校验与识别结果。Rust 在独立工作线程串行识别。Tauri 负责单实例、全局快捷键、菜单栏或托盘、窗口和登录自启。
- `mac.rs` 与 `Native.swift` 通过 C 接口连接原生平台能力。build.rs 从仓库根目录的 Swift 工程共享 Payload.swift 和 Capture.swift，因此 macOS 构建需要完整仓库。
- `win.rs` 使用 Win32 选区覆盖层、GDI、arboard 和 Windows OCR。屏幕内容只在确认选区后读取。Windows 交叉构建包未经真机验证。
- `linux.rs` 使用 GTK 剪贴板事件、xclip、maim 和 Tesseract。X11 预览阶段支持 UTF-8 文字和 PNG。截图及识别依赖本机工具，不经过云端。

## 构建与测试

在 desktop 目录使用 Node 22、pnpm 10、Rust stable 和各平台原生工具链。macOS 需要 Xcode 与支持 macOS 15.4 的 SDK。Windows 本机建议使用 MSVC、Windows SDK 和 WebView2。Linux 构建需要 GTK 3、WebKitGTK 4.1、AppIndicator、librsvg、libxdo 及 OpenSSL 开发包。

```sh
pnpm install --frozen-lockfile
pnpm test
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
pnpm tauri dev
```

| 目的 | 命令 |
| --- | --- |
| macOS 本机临时签名包 | `./scripts/package-mac.sh` |
| Windows 桌面与 MCP 可执行文件 | `pnpm build` 后执行 `cargo build --manifest-path src-tauri/Cargo.toml --release --locked --features custom-protocol --bins` |
| Linux 本机 Debian 包 | 按上行构建两个可执行文件，然后执行 `./scripts/package-linux.sh src-tauri/target/release/clipnest ../dist` |
| 旧版回归 | 在仓库根目录执行 `swift test` |

macOS 集成测试先执行 `pnpm build`，然后执行以下命令。测试专用构建使用独立剪贴板，读取自己 WebView 的渲染结果，输出 Desktop.png。测试结束后用正式构建命令重新打包，不要分发 smoke 构建。

```sh
cargo run --manifest-path src-tauri/Cargo.toml --release --features custom-protocol,smoke -- --demo
```

Linux 的 x11_roundtrip 测试默认跳过。只能在使用独立 Xvfb 的测试容器内运行，测试会向该虚拟显示器的剪贴板写入模拟数据。

```sh
CLIPNEST_TEST_XVFB=1 xvfb-run -a cargo test --manifest-path src-tauri/Cargo.toml x11_roundtrip -- --ignored
```

## 0.4.0 试用包验证记录

- 2026-12-15 在 macOS ARM64 以模拟记录通过 5 项前端测试、13 项 Rust 测试，另单独运行并通过 1 项模型下载与校验测试。Rust 格式与 Clippy 检查通过。三条模拟记录中，以「如何连接数据库」查询，关键词无匹配，语义仅命中 PostgreSQL 主机、端口和用户配置。样本仅验证链路，不能代表检索准确率。
- macOS 在独立剪贴板、临时数据库与真实 WebView 中验证图文、Vision OCR、最小面板布局、收藏、共享与撤回、语义检索、关闭保存以及清空。首次初始化 Vision 时等待时间较长。关闭保存后 SQLite 记录数为 0，完整性检查通过。试用包为本地临时签名，解压后签名校验通过，未公证。
- 通过 stdio 启动解压后的 macOS MCP 可执行文件，验证 5 个只读工具，以及同一连接内的私有记录隔离、授权后语义命中、撤销后不可见。未自动接入 Cursor、Codex 等实际客户端，未使用个人剪贴板或真实桌面内容。
- Linux ARM64 在离线 Debian 13 容器内通过 13 项测试，含 Xvfb 剪贴板、Tesseract 和 MCP 进程测试。deb 安装及两份可执行文件比对通过。虚拟桌面启动有 AppIndicator 和会话总线警告，未验证物理桌面托盘或 Wayland。
- Windows x64 从 macOS 交叉构建，检查了桌面程序、MCP 可执行文件、WebView2Loader.dll 的架构和导入依赖，压缩包完整性检验通过。未签名，未在 Windows 实机运行。

## 0.3.0 试用包验证记录

- macOS ARM64 应用已本地临时签名，签名校验和安装后的演示进程启动通过。测试构建使用单独命名的剪贴板验证 Rust 与 Swift 之间的文字和 PNG 往返。通过实际 WebView 验证模拟图 OCR、搜索、方向键、暂停、状态设置、清空。未公证。
- Windows x64 便携包在 Apple Silicon 上使用 `x86_64-pc-windows-gnu` 和 LLVM-MinGW 交叉编译。程序与同目录 x64 WebView2Loader.dll 的架构、动态依赖、前端资源依赖已检查。另通过 MSVC 目标 cargo check 与 Clippy。未在 Windows 实机运行，未做数字签名。
- Linux ARM64 在 Debian 13 容器内构建。使用 `scripts/package-linux.sh` 从可执行文件生成 deb，在独立容器内通过 dpkg 安装和文件比对，Xvfb 下运行了隔离剪贴板文字、图片往返及 Tesseract 识别测试。演示进程在 7 秒观察期内持续运行，虚拟环境出现无障碍总线和 AppIndicator 弃用提示，未验证真实桌面托盘。
- 7 项 Rust 共用测试、3 项前端测试、12 项旧 Swift 回归测试通过。Linux 额外执行 1 项 X11 集成测试。测试未采集个人剪贴板或真实屏幕，未改动实际登录项。实际授权、真实桌面框选、物理快捷键、跨应用粘贴和重新登录后自启仍待验证。
