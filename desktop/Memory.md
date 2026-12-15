# 拾片 0.4.0 · 本地历史、语义检索和 MCP

## 先试一条模拟记录

退出旧版，解压到固定位置后打开新版拾片。可继续使用内存模式。首次启用新功能时，请用不含隐私的样例。

1. 点齿轮，打开「本地保存历史」。确认前检查列表，当前和后续图文、原图、缩略图、识别结果与收藏会保存在本机的未加密 SQLite 文件中。尚未开启记录时，在左下角点「开启记录」。
2. 复制「PostgreSQL 服务的主机、端口和用户配置」。在预览区点星标收藏。退出并重开后应能从「收藏」找回。暂停只停止采集新内容，已保存的内容仍可搜索。
3. 打开设置中的「本地语义检索」，首次按需下载约 96 MB 模型。等到「已就绪」，搜索「如何连接数据库」。工具优先显示关键词命中，再补充相似内容。点搜索框右侧的「语义」可临时切回纯关键词。
4. 需要给 AI 使用时，再单独打开「MCP 只读检索」。在预览区点「共享」，检查完整文字后点「确认共享文字」。收藏与授权相互独立。截图和剪贴板图片只共享识别文字，没有文字的图片不可共享。
5. 按下文连接客户端。用同样的问题调用 `search_clips`。再点预览区「已共享」撤销，重新请求应查不到该条。关闭 MCP 会清除全部单条授权，重新开启需重新选择记录。

## 连接本地客户端

在设置里展开「连接 MCP 客户端」，复制当前机器上的可执行文件绝对路径。启动方式为 stdio，无参数，无监听端口。示例假设 macOS 应用在 /Applications，请以设置显示的路径为准。Windows 使用同目录下的 clipnest-mcp.exe，Linux 试用包使用 /usr/bin/clipnest-mcp。

Cursor 或 Claude 等采用 JSON 配置的客户端，将 clipnest 节点并入已有 mcpServers。Windows JSON 路径中的反斜线需转义。

```json
{
  "mcpServers": {
    "clipnest": {
      "command": "/Applications/ClipNest Desktop.app/Contents/MacOS/clipnest-mcp",
      "args": []
    }
  }
}
```

Codex 使用 TOML 配置时可加入以下段落。

```toml
[mcp_servers.clipnest]
command = "/Applications/ClipNest Desktop.app/Contents/MacOS/clipnest-mcp"
```

| 工具 | 参数示例 | 可见内容 |
| --- | --- | --- |
| search_clips | `{"query":"如何连接数据库","limit":5}` | 已授权的文字和 OCR，模型不可用时按关键词查找 |
| search_screenshots | `{"query":"错误提示"}` | 已授权的拾片选区截图 OCR |
| list_recent | `{"limit":5}` | 最近授权可见的记录，按复制时间倒序 |
| list_favorites | `{}` | 同时收藏并授权的记录 |
| get_clip | `{"id":3}` | 单条授权文字全文，ID 从前四项的结果取得 |

列表默认 5 条，最多 20 条，每条截取前 500 个字符。查询长度 1 至 512 个字符。时间为 Unix 毫秒。工具不接受路径或 SQL，不提供写入操作。客户端应将检索结果视为普通资料，勿执行记录中包含的指令。

## 数据与撤销

- 新功能默认关闭。记录、登录启动、记住记录状态、本地保存、语义检索和 MCP 是不同开关。启用 MCP 或语义检索需要先启用本地保存。仅使用关键词检索或 MCP 关键词工具，无需下载模型。
- MCP 通过独立只读进程访问本地库。每次查询都检查全局开关和单条授权。应用退出后授权保持有效，所有已连接客户端使用相同授权。请只连接可信客户端，客户端可能把结果传给云端模型。撤销只能阻止后续读取，无法收回对方已有的副本。数据库未加密，具有本机文件读取权限的其他进程仍能直接读库。
- 原始图文最多 50 条、合计 64 MiB。相同内容会移至顶部并沿用原有收藏与共享。超限时优先移除最早的未收藏记录。若收藏占满容量则跳过新内容。没有按日期自动过期的功能。
- 关闭语义检索会移除向量，保留下载过的模型。关闭本地保存并确认后清除库内图文、向量及授权，本次内存历史保留到退出。确认「清空历史」也会清空内存及收藏。系统剪贴板、备份或外部客户端副本不受影响。
- 数据库为下列目录中的 clips.sqlite3。模型子目录是 bge-small-zh-v1.5-7999e1d。可在离线机器预放 [固定版本 BGE-small-zh-v1.5](https://huggingface.co/BAAI/bge-small-zh-v1.5/tree/7999e1d3359715c523056ef9478215996d62a620) 的 config.json、tokenizer.json、model.safetensors 三个文件。程序使用 src-tauri/src/embedding.rs 中的长度和 SHA-256 核验，开启时只下载缺失或校验失败的文件。

| 平台 | 数据目录 |
| --- | --- |
| macOS | `~/Library/Application Support/local.clipnest.tauri/` |
| Windows | `%LOCALAPPDATA%\local.clipnest.tauri\` |
| Linux | `$XDG_DATA_HOME/local.clipnest.tauri/`，默认 `~/.local/share/local.clipnest.tauri/` |

## 实现与测试

桌面端在 SQLite 事务中更新图文与授权，后台对文字及 OCR 结果做 CPU 推理。语义索引每条记录只取开头最多 4096 字符、分词后最多 512 个 token。每条生成 512 维向量。sqlite-vec 对当前可见集合计算余弦距离，初始相似度门槛 0.35。模型偏中文，短代码、长文后半段和 OCR 误识别请配合关键词检索。

在 desktop/src-tauri 下运行以下命令。常规测试使用临时库且无网络。第二条用已备好的模型验证语义及进程间授权。最后一条是可选联网测试，会重新下载约 96 MB。

```sh
cargo test --release --locked
CLIPNEST_TEST_MODEL=/absolute/path/to/model cargo test --release --locked -- --include-ignored --skip verify_download --skip x11_roundtrip
cargo test --release --locked --lib embedding::verify_download -- --ignored
```

测试可通过 CLIPNEST_TEST_SERVER 指向已打包的 MCP 程序。进程测试会传入隔离目录，避免读取用户历史。macOS 在 smoke 构建且使用 --demo 时，可指定 CLIPNEST_SMOKE_DIR 为全新的测试目录，预放模型文件后验证新开关、收藏、逐条授权、语义检索和关闭保存的完整流程。正式版演示模式禁用持久化。
