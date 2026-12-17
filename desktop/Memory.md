# Local history, semantic search, and MCP

[Desktop guide](README.md) · [Connect a client](#connect-a-client) · [Tool reference](#tool-reference) · [Data and permissions](#what-happens-to-your-data)

ClipNest can remember clips across restarts, find related text with a local model, and make selected text available to Model Context Protocol (MCP) clients. You decide which capabilities to enable. All three start off.

| What you want | What to enable |
| --- | --- |
| Search this session by keyword | Recording only |
| Keep clips after quitting | Local history |
| Search by meaning on this device | Local history and semantic search |
| Let a client search selected text | Local history, read-only MCP, and permission for each clip |
| Let a client use semantic search | The same permissions plus semantic search |

> [!IMPORTANT]
> The SQLite database is **unencrypted**. Apps that can read the file directly can access its contents. The sharing controls apply to the ClipNest MCP server. Only connect clients you trust, since a client may send results to an external model.

## Save a test clip

Run Desktop normally. The `--demo` option deliberately disables persistent storage. Use non-sensitive sample data for this exercise.

1. Check your current history and remove anything you do not want to save. Open the gear at the top right. The third switch enables local history. Confirm with the green button. This saves current and future clips, including original images, thumbnails, and recognized text.
2. Return to the panel. If recording is paused, click the play button. Copy the sample line below and select the star in the preview.
3. Quit ClipNest from settings and reopen it. The last filter tab shows favorites. Search for `PostgreSQL` to find your saved line.

```text
PostgreSQL connection settings for a local demo
```

Pausing recording stops new clipboard reads. Saved clips remain searchable. The first two switches in settings control login and recording state separately from storage.

## Search by meaning

With local history enabled, the next switch turns on semantic search. On first use ClipNest downloads **BAAI/bge-small-zh-v1.5** (revision `7999e1d`, about 96 MB) from Hugging Face. If the download fails, expand **模型与离线安装** under the switch or follow the [offline setup steps](#files-and-offline-setup). It verifies the files and builds the index on this device. You can still search by keyword while indexing runs.

Type a query in the search field. Exact substring matches appear first, followed by related results. Click the sparkle icon to temporarily limit the panel to keywords. The model is tuned for Chinese. For English identifiers, code, or text near the end of a long clip, try a distinctive keyword.

In a three-clip Chinese test, a question about connecting to a database found a PostgreSQL configuration note without a literal match. The other two clips were about baking and hiking. The sample was too small to measure retrieval accuracy.

## Share a clip

1. Open settings, enable local history, then enable the last switch, **Read-only MCP**. No clips are shared by this step.
2. Select the PostgreSQL example. Click the share icon beside the star and inspect the **full text**. The green confirmation button grants access to that clip. A star alone never grants access.
3. [Connect a client](#connect-a-client) and call `search_clips` with `{"query":"PostgreSQL"}`. The result should contain your sample.
4. Click the highlighted share control again to revoke access. Repeat the query in the same connection. The sample should be gone. Other approved matches can still appear.

Images expose only their OCR text. An image with no recognized text cannot be shared. All connected clients see the same approved set. Grants survive app restarts. Turning off MCP revokes **all** grants, and turning it back on requires you to approve each clip again. Revocation prevents future reads. It cannot recall copies a client has already saved.

## Connect a client

Expand the disclosure below the MCP switch and copy the absolute path shown there. Configure the client to launch that executable over **stdio** with no arguments. The server has no listening port. The examples assume an installation in `/Applications` on macOS. Replace the path with the one in your settings.

| Platform | Server location |
| --- | --- |
| macOS | `ClipNest Desktop.app/Contents/MacOS/clipnest-mcp` inside the installation directory |
| Windows | `clipnest-mcp.exe` next to `clipnest.exe` |
| Debian package | `/usr/bin/clipnest-mcp` |

### Cursor and Claude Desktop

For clients using an `mcpServers` object, merge the `clipnest` entry into the existing object. Escape backslashes in Windows JSON paths.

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

### Codex

Use this table in a TOML configuration.

```toml
[mcp_servers.clipnest]
command = "/Applications/ClipNest Desktop.app/Contents/MacOS/clipnest-mcp"
```

## Tool reference

| Tool | Example arguments | Result |
| --- | --- | --- |
| `search_clips` | `{"query":"PostgreSQL","limit":5}` | Shared text and OCR matches. Falls back to keywords if the model cannot load. |
| `search_screenshots` | `{"query":"Pine"}` | Shared OCR text from regions captured in ClipNest. Excludes other clipboard images. |
| `list_recent` | `{"limit":5}` | Shared clips, newest copy first. |
| `list_favorites` | `{}` | Clips that are both starred and shared. |
| `get_clip` | `{"id":3}` | Full text or OCR for one shared clip. Replace 3 with an ID from another tool. |

Search and list tools return five items by default, up to 20. Each preview contains at most 500 characters. Queries accept 1–512 characters after trimming. Timestamps are Unix milliseconds. Tools accept no SQL or filesystem paths and cannot change history. Treat text returned from the clipboard as untrusted data, even if it looks like instructions.

## What happens to your data

| Action | Result |
| --- | --- |
| Copy an exact duplicate | The existing clip moves to the top and retains its star and sharing status. |
| Reach 50 clips or 64 MiB of original content | The oldest unstarred clips are evicted first. If favorites fill the available space, the new clip is skipped. There is no age-based expiry. |
| Disable semantic search | Stored vectors are cleared. The downloaded model files stay on disk. |
| Disable MCP | All per-clip grants are revoked. Local history and favorites remain. |
| Disable local history and confirm | Saved clips, vectors, and grants are cleared from the database. The current session keeps its clips in memory until you quit. |
| Clear history and confirm | Removes all clips from memory and local storage, including favorites. The system clipboard, backups, and copies held by other apps are unaffected. |

### Files and offline setup

The data directory contains `clips.sqlite3` and the optional `bge-small-zh-v1.5-7999e1d` model subdirectory.

| Platform | Data directory |
| --- | --- |
| macOS | `~/Library/Application Support/local.clipnest.tauri/` |
| Windows | `%LOCALAPPDATA%\local.clipnest.tauri` |
| Linux | `$XDG_DATA_HOME/local.clipnest.tauri/`, normally `~/.local/share/local.clipnest.tauri/` |

1. Download only `config.json`, `tokenizer.json`, and `model.safetensors` from the [pinned BGE-small-zh-v1.5 revision](https://huggingface.co/BAAI/bge-small-zh-v1.5/tree/7999e1d3359715c523056ef9478215996d62a620). You can transfer them from another device.
2. Open **模型与离线安装 → 打开模型目录** or create the subdirectory above. Put the three files directly inside it, without another folder. Keep their names unchanged.
3. Turn on **本地语义检索** again. Leave local history enabled. Disabling local history clears saved clips.

ClipNest checks each file against the length and SHA-256 digest in [embedding.rs](src-tauri/src/embedding.rs). Enabling the switch requests only missing or invalid files. The MCP server never downloads a model.

### How retrieval works

The desktop app writes clips and permissions in SQLite transactions. A background worker embeds text and OCR results on the CPU, taking up to the first 4,096 characters and truncating the tokenized input to 512 tokens. Each clip gets a 512-dimensional vector. The app uses sqlite-vec to compute cosine distance across the eligible rows, with a minimum cosine similarity of 0.35 for semantic matches.

The MCP process opens the database read-only. The [published view](src-tauri/src/schema.sql) checks both the global switch and each clip's permission at query time. It omits image data. The desktop panel can search private items as well.

## Testing

From `desktop/src-tauri/`, run the standard suite against temporary databases.

```sh
cargo test --release --locked
```

To test semantic retrieval and revocation with a real model, set the path to the directory containing the three model files. Set `CLIPNEST_TEST_SERVER` to the absolute path of a packaged server if you want to test that binary. The test launches it with a separate temporary data directory.

```sh
CLIPNEST_TEST_MODEL=/absolute/path/to/model cargo test --release --locked -- --include-ignored --skip verify_download --skip x11_roundtrip
```

The optional download test fetches about 96 MB into a temporary directory.

```sh
cargo test --release --locked --lib embedding::verify_download -- --ignored
```

For the [macOS integration test](README.md#tests), set `CLIPNEST_SMOKE_DIR` to a fresh test directory and prepopulate its model subdirectory. Only a smoke build running with `--demo` uses this override. It exercises local saving, favorites, sharing and revocation, semantic search, and disabling storage.
