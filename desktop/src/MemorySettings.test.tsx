import React from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import { MemorySettings } from "./MemorySettings";
import type { Snapshot } from "./search";

it("下载前就能找到指定模型、离线文件和本机目录", () => {
  const dir = "/test/path with spaces/bge-small-zh-v1.5-7999e1d";
  const data = {
    items: [],
    storage_available: true,
    persistent: true,
    semantic: false,
    installing: false,
    ready: false,
    model_dir: dir,
  } as Snapshot;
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
    "打开模型目录",
  ]) {
    expect(html).toContain(text);
  }
});
