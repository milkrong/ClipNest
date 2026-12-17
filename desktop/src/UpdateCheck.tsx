import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { version } from "../package.json";

type State =
  | { status: "idle" | "checking" | "current" }
  | { status: "available"; version: string }
  | { status: "error"; message: string };

export function UpdateCheck({ openDownloads }: { openDownloads: () => void }) {
  const [state, setState] = useState<State>({ status: "idle" });

  async function check() {
    setState({ status: "checking" });
    try {
      const latest = await invoke<string | null>("check_update");
      setState(
        latest
          ? { status: "available", version: latest }
          : { status: "current" },
      );
    } catch (error) {
      setState({ status: "error", message: String(error) });
    }
  }

  return (
    <div className="setting">
      <div>
        <b>拾片 v{version}</b>
        <p role="status">
          {state.status === "idle" && "手动检查稳定版，不会自动安装。"}
          {state.status === "checking" && "正在检查更新…"}
          {state.status === "current" && "已是最新版本。"}
          {state.status === "available" && "发现新版本 v" + state.version}
          {state.status === "error" && state.message}
        </p>
      </div>
      {state.status === "available" ? (
        <button className="primary" onClick={openDownloads}>
          前往下载
        </button>
      ) : (
        <button disabled={state.status === "checking"} onClick={check}>
          {state.status === "error" ? "重新检查" : "检查更新"}
        </button>
      )}
    </div>
  );
}
