import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { MemorySettings } from "./MemorySettings";
import type { Snapshot } from "./search";

it("下载前就能找到指定模型、离线文件和本机目录", () => {
  const dir = "/test/path with spaces/bge-small-zh-v1.5-7999e1d";
  const data: Snapshot = {
    items: [],
    storage_available: true,
    persistent: true,
    semantic: false,
    installing: false,
    ready: false,
    model_dir: dir,
    model_url:
      "https://huggingface.co/BAAI/bge-small-zh-v1.5/tree/7999e1d3359715c523056ef9478215996d62a620",
    server: null,
    pending: 0,
    notice: "",
    conflict: "",
    mcp: false,
    recording: false,
    edit_after_capture: true,
    editing: null,
    login: false,
    remember: false,
    mac: false,
    demo: false,
  };
  const html = renderToStaticMarkup(
    <MemorySettings
      data={data}
      act={async () => {}}
      confirmStorage={() => {}}
    />,
  );
  for (const text of [
    "BAAI/bge-small-zh-v1.5",
    "离线安装",
    "config.json",
    "tokenizer.json",
    "model.safetensors",
    dir,
    data.model_url,
    "打开模型目录",
  ]) {
    expect(html).toContain(text);
  }
});
