import React from "react";
import type { Snapshot } from "./search";

type Props = {
  data: Snapshot;
  act: (op: string, item?: number, value?: boolean) => Promise<void>;
  confirmStorage: () => void;
};
export function MemorySettings({ data, act, confirmStorage }: Props) {
  const shared = data.items.filter((e) => e.shared).length;
  const path = data.server;
  return (
    <>
      <label className="setting">
        <div>
          <b>本地保存历史</b>
          <p>
            {!data.storage_available
              ? "本次会话仅使用内存。"
              : data.persistent
                ? "重启后恢复图文和收藏。数据库未加密。"
                : "默认退出即清空。开启后可使用语义检索和 MCP。"}
          </p>
        </div>
        <input
          id="persist"
          type="checkbox"
          role="switch"
          checked={data.persistent}
          disabled={!data.storage_available || data.installing}
          onChange={confirmStorage}
        />
      </label>
      {data.persistent && (
        <>
          <label className="setting">
            <div>
              <b>本地语义检索</b>
              <p>
                {data.installing
                  ? "正在下载或校验模型…"
                  : data.semantic
                    ? data.pending
                      ? "还有 " + data.pending + " 条待索引，关键词仍可用。"
                      : "已就绪 · 搜索时自动匹配相关内容。"
                    : data.ready
                      ? "优先使用本机模型，校验失败时重新下载。"
                      : "开启时从 Hugging Face 下载约 96 MB 中文模型。"}
              </p>
            </div>
            <input
              id="semantic"
              type="checkbox"
              role="switch"
              checked={data.semantic}
              disabled={data.installing}
              onChange={(e) => act("semantic", undefined, e.target.checked)}
            />
          </label>
          <label className="setting">
            <div>
              <b>MCP 只读检索{data.mcp && " · 已共享 " + shared + " 条"}</b>
              <p>
                {data.mcp
                  ? "退出后共享仍有效。关闭会撤销全部授权。"
                  : "开启后仍需逐条授权。仅提供文字和 OCR，收藏不会自动共享。"}
              </p>
            </div>
            <input
              id="mcp"
              type="checkbox"
              role="switch"
              checked={data.mcp}
              onChange={(e) => act("mcp", undefined, e.target.checked)}
            />
          </label>
          {data.mcp && (
            <details className="connection">
              <summary>连接 MCP 客户端</summary>
              <p>
                将下面的可执行文件设为本地 stdio
                命令，无需参数。所有连接的客户端共用同一份授权，客户端可能将内容发往云端。
              </p>
              <code>
                {path || "未找到同目录的 clipnest-mcp，请检查安装包。"}
              </code>
            </details>
          )}
        </>
      )}
    </>
  );
}
