import React, {
  useState,
  useRef,
  useEffect,
  useCallback,
  useMemo,
} from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Layers,
  Scan,
  Settings,
  ArrowLeft,
  Search,
  X,
  Copy,
  Pause,
  Play,
  ScanText,
  Trash2,
  Power,
  Type,
  ShieldCheck,
  ClipboardList,
  Check,
  History,
  ArrowDown,
  ArrowUp,
} from "lucide-react";
import { Category, Entry, filter, labels, selected, Snapshot } from "./search";
import "./style.css";
const time = (n: number) =>
  new Date(n).toLocaleTimeString("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
function Picture({ entry }: { entry: Entry }) {
  const [url, setUrl] = useState("");
  useEffect(() => {
    let live = true;
    invoke<string>("preview", { id: entry.id })
      .then((v) => {
        if (live) setUrl(v);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [entry.id]);
  return (
    <div className="canvas">
      <img src={url || entry.thumb || ""} alt={entry.info} />
    </div>
  );
}
function App() {
  const [data, setData] = useState<Snapshot>();
  const [query, setQuery] = useState("");
  const [category, setCat] = useState<Category>("all");
  const [id, select] = useState<number>();
  const [page, setPage] = useState<"list" | "settings" | "clear">("list");
  const [error, setError] = useState("");
  const search = useRef<HTMLInputElement>(null);
  const active = useRef<HTMLButtonElement>(null);
  const revision = useRef(0);
  const load = useCallback(async () => {
    const seq = ++revision.current;
    try {
      const next = await invoke<Snapshot>("snapshot");
      if (seq === revision.current) setData(next);
    } catch (e) {
      setError(String(e));
    }
  }, []);
  function reset() {
    setPage("list");
    setQuery("");
    setCat("all");
    select(undefined);
    setError("");
    requestAnimationFrame(() => search.current?.focus());
  }
  useEffect(() => {
    const subscriptions = [
      listen("changed", load),
      listen("opened", () => {
        reset();
        void load();
      }),
    ];
    window.addEventListener("focus", load);
    void load();
    return () => {
      subscriptions.forEach((s) => s.then((f) => f()));
      window.removeEventListener("focus", load);
    };
  }, [load]);
  const items = useMemo(
    () => filter(data?.items || [], category, query),
    [data?.items, category, query],
  );
  const entry = selected(items, id);
  async function act(op: string, item?: number, value?: boolean) {
    setError("");
    try {
      await invoke("perform", { op, id: item, value });
      if (["copy", "ocr", "hide", "clear"].includes(op)) reset();
      await load();
    } catch (err) {
      setError(String(err));
      await load();
    }
  }
  useEffect(() => {
    active.current?.scrollIntoView({ block: "nearest" });
  }, [entry?.id, page]);
  useEffect(() => {
    if (page === "list") search.current?.focus();
  }, [page, !!data]);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (e.isComposing || e.keyCode === 229) return;
      if (e.key === "Escape") {
        e.preventDefault();
        if (page !== "list") {
          setPage(page === "clear" ? "settings" : "list");
          return;
        }
        if (query) {
          setQuery("");
          return;
        }
        void act("hide");
        return;
      }
      if (page !== "list") return;
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        select(selected(items, id, e.key === "ArrowDown" ? 1 : -1)?.id);
        search.current?.focus();
      }
      if (
        e.key === "Enter" &&
        entry &&
        !(e.target instanceof HTMLButtonElement)
      ) {
        e.preventDefault();
        void act("copy", entry.id);
      }
    }
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  });
  if (!data) return <div className="empty">{error || "正在打开拾片…"}</div>;
  const mod = data.mac ? "⌃⌥" : "Ctrl+Alt+";
  const paste = data.mac ? "⌘V" : "Ctrl+V";
  const setting = (key: "login" | "remember", title: string, desc: string) => (
    <label className="setting">
      <div>
        <b>{title}</b>
        <p>{desc}</p>
      </div>
      <input
        type="checkbox"
        role="switch"
        checked={data[key]}
        disabled={key === "login" && data.demo}
        onChange={(e) => act(key, undefined, e.target.checked)}
      />
    </label>
  );
  const text = entry?.text;
  const empty = !data.items.length;
  return (
    <main>
      <header>
        <div className="brand">
          <div className="logo">
            <Layers size={21} strokeWidth={2.3} />
          </div>
          拾片 <span>ClipNest</span>
        </div>
        {data.demo && <small className="demo">演示模式</small>}
        <div className="spacer" />
        {page === "list" ? (
          <>
            <button className="quiet" onClick={() => act("toggle")}>
              {data.recording ? <Pause /> : <Play />}
              {data.recording ? "暂停记录" : "开启记录"}
            </button>
            <button
              className="primary"
              disabled={data.demo}
              onClick={() => act("capture")}
            >
              <Scan />
              选区截图 <kbd>{mod}A</kbd>
            </button>
            <button
              title="设置"
              className="icon"
              onClick={() => setPage("settings")}
            >
              <Settings />
            </button>
          </>
        ) : (
          <button onClick={() => setPage("list")}>
            <ArrowLeft />
            返回历史
          </button>
        )}
      </header>
      {(error || data.notice || data.conflict) && (
        <div role="alert">
          {error || data.notice || data.conflict}
          {(error || data.notice) && (
            <button title="关闭提示" onClick={() => act("dismiss")}>
              <X />
            </button>
          )}
        </div>
      )}
      {page === "list" ? (
        <div className="workspace">
          <aside>
            <div className="search">
              <Search />
              <input
                ref={search}
                type="text"
                spellCheck={false}
                autoComplete="off"
                aria-label="搜索"
                placeholder="搜索文字、图中文字或尺寸"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  select(undefined);
                }}
              />
              {query && (
                <button
                  title="清除搜索"
                  onClick={() => {
                    setQuery("");
                    search.current?.focus();
                  }}
                >
                  <X />
                </button>
              )}
            </div>
            <nav>
              {(Object.keys(labels) as Category[]).map((k) => (
                <button
                  aria-pressed={category === k}
                  key={k}
                  onClick={() => {
                    setCat(k);
                    select(undefined);
                    search.current?.focus();
                  }}
                >
                  {labels[k]}
                </button>
              ))}
            </nav>
            <section className="list">
              {items.map((e) => (
                <button
                  key={e.id}
                  ref={entry?.id === e.id ? active : undefined}
                  className="row"
                  aria-current={entry?.id === e.id}
                  onMouseDown={(ev) => ev.preventDefault()}
                  onClick={() => {
                    select(e.id);
                    search.current?.focus();
                  }}
                  onDoubleClick={() => act("copy", e.id)}
                >
                  {e.thumb ? (
                    <img className="thumb" src={e.thumb} alt="" />
                  ) : (
                    <span className="thumb">
                      <Type />
                    </span>
                  )}
                  <div>
                    <strong>
                      {e.text?.slice(0, 120).trim().split("\n")[0] ||
                        (e.kind === "shot" ? "选区截图" : "剪贴板图片")}
                    </strong>
                    <small>
                      {labels[e.kind]} · {e.info}
                      <time>{time(e.time)}</time>
                    </small>
                  </div>
                </button>
              ))}
              {!items.length && (
                <p className="hint">
                  {empty ? "新复制的图文会显示在这里" : "没有匹配项"}
                </p>
              )}
            </section>
          </aside>
          {entry ? (
            <section className="preview">
              <div className="line">
                <span className="tag">{labels[entry.kind]}</span>
                {entry.info} <span className="spacer" />
                {time(entry.time)}
                <button
                  className="icon"
                  title="移除这条记录"
                  onClick={() => act("remove", entry.id)}
                >
                  <Trash2 />
                </button>
              </div>
              {entry.kind === "text" ? (
                <pre>
                  {text?.slice(0, 12000)}
                  {text && text.length > 12000
                    ? "\n… 仅预览前 12000 个字符，复制将保留全文。"
                    : ""}
                </pre>
              ) : (
                <>
                  <Picture key={entry.id} entry={entry} />
                  <div className="ocr">
                    <div className="line">
                      <ScanText />
                      图中文字
                      <span className="spacer" />
                      {text && (
                        <button onClick={() => act("ocr", entry.id)}>
                          复制文字
                        </button>
                      )}
                    </div>
                    <p>
                      {text === null
                        ? "正在本机识别…"
                        : text || "未识别到文字，请检查系统 OCR 语言包"}
                    </p>
                  </div>
                </>
              )}
              <div className="actions">
                <small>复制后按 {paste} 粘贴</small>
                <button
                  className="primary"
                  onClick={() => act("copy", entry.id)}
                >
                  <Copy />
                  复制{entry.kind === "text" ? "文字" : "原图"}
                  <kbd>↵</kbd>
                </button>
              </div>
            </section>
          ) : (
            <section className="empty">
              <span className="illustration">
                <ClipboardList size={32} />
              </span>
              <h2>
                {empty
                  ? data.recording
                    ? "等待第一条记录"
                    : "把截图和文字放在一起"
                  : "换个关键词试试"}
              </h2>
              <p>
                {empty
                  ? data.recording
                    ? "在其他应用中复制图文，或按 " + mod + "A 框选截图。"
                    : "开启后只记录新复制的图文，退出即清空。\n复制密码等敏感内容前，请先暂停记录。"
                  : "也可以切换类型，按缩略图找回图片。"}
              </p>
              {empty ? (
                !data.recording && (
                  <button className="primary" onClick={() => act("toggle")}>
                    <Play />
                    开启记录
                  </button>
                )
              ) : (
                <button onClick={reset}>查看全部</button>
              )}
            </section>
          )}
        </div>
      ) : page === "settings" ? (
        <section className="settings">
          <h2>启动与记录</h2>
          {setting(
            "login",
            "登录时自动启动",
            "登录后常驻" +
              (data.mac ? "菜单栏" : "系统托盘") +
              "，不弹出历史面板。",
          )}
          {setting(
            "remember",
            "记住上次记录状态",
            data.remember && data.recording
              ? "下次启动会自动记录新复制的图文。"
              : "只记住开启或暂停，关闭此项后下次启动默认暂停。",
          )}
          <div className="setting">
            <div>
              <b>历史记录 · {data.items.length} / 50</b>
              <p>原始图文合计上限 64 MiB，退出即清空。</p>
            </div>
            <button
              className="danger"
              disabled={empty}
              onClick={() => setPage("clear")}
            >
              <Trash2 />
              清空历史
            </button>
          </div>
          <div className="line">
            <ShieldCheck />
            本机识别 · 无云端同步
            <span className="spacer" />
            <button onClick={() => act("quit")}>
              <Power />
              退出拾片
            </button>
          </div>
        </section>
      ) : (
        <section className="empty">
          <h2>清空全部 {data.items.length} 条历史？</h2>
          <p>无法撤销。系统剪贴板中的内容会保留。</p>
          <div className="line">
            <button onClick={() => setPage("settings")}>取消</button>
            <button className="danger" onClick={() => act("clear")}>
              确认清空
            </button>
          </div>
        </section>
      )}
      <footer>
        <span className={"dot " + (data.recording ? "on" : "")} />
        {data.recording
          ? "记录中 · " + data.items.length + " 条"
          : "已暂停 · 截图仅复制"}
        <span className="spacer" />
        <History />
        {mod}V 历史 <span />
        <ArrowUp />
        <ArrowDown /> 选择 <span />
        <Check /> Enter 复制
      </footer>
    </main>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
