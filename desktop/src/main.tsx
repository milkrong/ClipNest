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
  Link2,
  Star,
  Sparkles,
  Share2,
  Scan,
  Pencil,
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
} from "lucide-react";
import { Category, Entry, filter, labels, selected, Snapshot } from "./search";
import "./style.css";
import { Editor } from "./Editor";
import { UpdateCheck } from "./UpdateCheck";
import { MemorySettings } from "./MemorySettings";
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
  const [page, setPage] = useState<
    "list" | "settings" | "clear" | "storage" | "share"
  >("list");
  const [grant, setGrant] = useState<number>();
  const [useAI, setUseAI] = useState(true);
  const [rank, setRank] = useState<{ query: string; ids: number[] }>();
  const ai = !!data?.semantic && useAI;
  const liveQuery = ai && !data?.editing && page === "list" ? query.trim() : "";
  const sharing = data?.items.find((e) => e.id === grant);
  const back = page === "clear" || page === "storage" ? "settings" : "list";
  useEffect(() => {
    setRank(undefined);
    if (!liveQuery) return;
    let live = true;
    const timer = setTimeout(() => {
      invoke<number[]>("ranked", { query: liveQuery })
        .then((ids) => {
          if (live) setRank({ query: liveQuery, ids });
        })
        .catch((e) => {
          if (live) {
            setError(String(e));
            setRank({ query: liveQuery, ids: [] });
          }
        });
    }, 300);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [liveQuery, data?.pending]);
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
    () =>
      filter(
        data?.items || [],
        category,
        query,
        liveQuery && rank?.query === liveQuery ? rank.ids : [],
      ),
    [data?.items, category, query, liveQuery, rank],
  );
  const entry = selected(items, id);
  async function act(op: string, item?: number, value?: boolean) {
    setError("");
    try {
      await invoke("perform", { op, id: item, value });
      if (op === "persist") setPage("settings");
      if (op === "share") setPage("list");
      if (op === "semantic" && value) setUseAI(true);
      if (["copy", "ocr", "hide", "clear"].includes(op)) reset();
      if (["remove", "toggle"].includes(op)) search.current?.focus();
      await load();
    } catch (err) {
      setError(String(err));
      await load();
    }
  }
  useEffect(() => {
    active.current?.scrollIntoView({ block: "nearest" });
  }, [entry?.id, page, data?.editing?.id]);
  useEffect(() => {
    if (page === "list") search.current?.focus();
  }, [page, !!data, data?.editing?.id]);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (data?.editing || e.isComposing || e.keyCode === 229) return;
      if (e.key === "Escape") {
        e.preventDefault();
        if (page !== "list") {
          setPage(back);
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
  if (data.editing)
    return (
      <Editor
        key={data.editing.id}
        id={data.editing.id}
        recording={data.recording}
        demo={data.demo}
        onExit={(copied) => {
          if (copied) reset();
          void load();
        }}
      />
    );
  const mod = data.mac ? "⌃⌥" : "Ctrl+Alt+";
  const paste = data.mac ? "⌘V" : "Ctrl+V";
  const setting = (
    key: "login" | "remember" | "edit_after_capture",
    title: string,
    desc: string,
  ) => (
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
  const demo = data.demo && <small className="demo">演示模式</small>;
  const toggle = data.recording ? "暂停记录" : "开启记录";
  return (
    <main>
      <header>
        {page === "list" ? (
          <>
            <div className="search">
              <Search />
              <input
                ref={search}
                type="text"
                spellCheck={false}
                autoComplete="off"
                aria-label="搜索"
                placeholder={ai ? "关键词或语义搜索" : "搜索剪贴板或图中文字"}
                title="按文字、图中文字或尺寸搜索，↑↓ 选择，回车复制"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  select(undefined);
                }}
              />
              {data.semantic && (
                <button
                  className="semantic"
                  aria-pressed={ai}
                  title={ai ? "语义检索已开启，点击仅用关键词" : "启用语义检索"}
                  onClick={() => {
                    setUseAI(!useAI);
                    select(undefined);
                    search.current?.focus();
                  }}
                >
                  <Sparkles />
                  {ai ? "语义" : ""}
                </button>
              )}
              {query && (
                <button
                  aria-label="清除搜索"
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
            {demo}
            <button
              className="capture"
              title={
                data.demo ? "使用示例图片模拟截图" : "选区截图 " + mod + "A"
              }
              onClick={() => act("capture")}
            >
              <Scan />
              截图 <kbd>{mod}A</kbd>
            </button>
            <button
              title="设置"
              aria-label="设置"
              className="icon"
              onClick={() => setPage("settings")}
            >
              <Settings />
            </button>
          </>
        ) : (
          <>
            <button onClick={() => setPage(back)}>
              <ArrowLeft />
              {back === "settings" ? "返回设置" : "返回历史"}
            </button>
            <span className="spacer" />
            {demo}
          </>
        )}
      </header>
      {(error || data.notice || data.conflict) && (
        <div role="alert">
          {error || data.notice || data.conflict}
          {(error || data.notice) && (
            <button
              aria-label="关闭提示"
              title="关闭提示"
              onClick={() => act("dismiss")}
            >
              <X />
            </button>
          )}
        </div>
      )}
      {page === "list" ? (
        <>
          <div className={empty ? "workspace blank" : "workspace"}>
            {!empty && (
              <aside>
                <nav aria-label="按类型筛选">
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
                      aria-label={
                        labels[e.kind] + " " + (e.text?.slice(0, 120) || e.info)
                      }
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
                          {/^https?:\/\//i.test(e.text || "") ? (
                            <Link2 />
                          ) : (
                            <Type />
                          )}
                        </span>
                      )}
                      <strong>
                        {e.text?.slice(0, 120).trim().split("\n")[0] ||
                          (e.kind === "shot" ? "选区截图" : "剪贴板图片")}
                      </strong>
                      {e.favorite && (
                        <Star className="marked" aria-label="已收藏" />
                      )}
                      {e.shared && (
                        <Share2 className="published" aria-label="已共享文字" />
                      )}
                      <time>{time(e.time)}</time>
                    </button>
                  ))}
                </section>
              </aside>
            )}
            {entry ? (
              <section className="preview" key={entry.id}>
                <div className="line">
                  <span className="tag">{labels[entry.kind]}</span>
                  <span className="info">{entry.info}</span>
                  <span className="spacer" />
                  {data.mcp && (
                    <button
                      className="share"
                      aria-pressed={entry.shared}
                      title={
                        entry.shared
                          ? "撤销 MCP 共享"
                          : text
                            ? "共享文字给 MCP"
                            : "没有可共享的文字"
                      }
                      disabled={!text?.trim()}
                      onClick={() => {
                        if (entry.shared) {
                          void act("share", entry.id, false);
                        } else {
                          setGrant(entry.id);
                          setPage("share");
                        }
                      }}
                    >
                      <Share2 />
                      {entry.shared ? "已共享" : "共享"}
                    </button>
                  )}
                  <button
                    className="icon favorite"
                    aria-pressed={entry.favorite}
                    title={entry.favorite ? "取消收藏" : "收藏"}
                    onClick={() => act("favorite", entry.id, !entry.favorite)}
                  >
                    <Star />
                  </button>
                  <button
                    className="icon"
                    title="移除这条记录"
                    aria-label="移除这条记录"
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
                    <Picture entry={entry} />
                    <div className="ocr">
                      <div className="line">
                        <ScanText />
                        图中文字
                      </div>
                      <p>
                        {text === null
                          ? "正在本机识别…"
                          : text || "未识别到文字，请检查系统 OCR 语言包"}
                      </p>
                    </div>
                  </>
                )}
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
                      : "开启剪贴板历史"
                    : liveQuery && !rank
                      ? "正在本机检索…"
                      : "没有匹配的记录"}
                </h2>
                <p>
                  {empty
                    ? data.recording
                      ? "在其他应用中复制图文，或按 " + mod + "A 框选截图。"
                      : (data.persistent
                          ? "新复制的图文将保存在本机。"
                          : "只记录新复制的图文，退出即清空。") +
                        "\n复制密码等敏感内容前，请先暂停记录。"
                    : "试试其他关键词或类型。"}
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
          {(!empty || data.recording) && (
            <footer>
              <button
                className="quiet"
                title={
                  data.recording ? "暂停记录" : "开启记录，暂停时截图仅复制"
                }
                aria-label={toggle}
                onClick={() => act("toggle")}
              >
                {data.recording ? <Pause className="on" /> : <Play />}
                {data.recording ? "记录中" : "开启记录"}
              </button>
              <small>
                {items.length === data.items.length
                  ? data.items.length
                  : items.length + " / " + data.items.length}{" "}
                条
              </small>
              <span className="spacer" />
              {entry && (
                <>
                  {entry.kind !== "text" && (
                    <button
                      className="edit-image"
                      title="编辑图片"
                      onClick={() => act("edit", entry.id)}
                    >
                      <Pencil />
                      编辑
                    </button>
                  )}
                  {entry.kind !== "text" && text && (
                    <button
                      className="extract"
                      onClick={() => act("ocr", entry.id)}
                    >
                      复制文字
                    </button>
                  )}
                  <button
                    className="primary"
                    title={"回车复制，回到目标应用按 " + paste + " 粘贴"}
                    onClick={() => act("copy", entry.id)}
                  >
                    <Copy />
                    复制{entry.kind === "text" ? "文字" : "原图"}
                    <kbd>↵</kbd>
                  </button>
                </>
              )}
            </footer>
          )}
        </>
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
          {setting(
            "edit_after_capture",
            "截图后打开编辑器",
            "确认后才复制和记录。关闭后截图直接复制。",
          )}
          <MemorySettings
            data={data}
            act={act}
            confirmStorage={() => setPage("storage")}
          />
          <div className="setting">
            <div>
              <b>历史记录 · {data.items.length} / 50</b>
              <p>原始图文上限 64 MiB，收藏不自动淘汰。</p>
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
          <UpdateCheck openDownloads={() => act("downloads")} />
          <div className="line shortcuts">
            <span>{mod}V 历史</span>
            <span>{mod}A 截图</span>
            <span>↑↓ 选择</span>
            <span>回车复制</span>
            <span>{paste} 粘贴</span>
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
      ) : page === "share" ? (
        <section className="empty grant">
          <h2>
            允许 MCP 读取以下{sharing?.kind === "text" ? "文字" : "识别结果"}？
          </h2>
          <p>
            任何已连接的客户端都能读取全文，可能转发给云端模型。不会提供原图。
          </p>
          <pre>{sharing?.text || "此记录已移除"}</pre>
          <div className="line">
            <button onClick={() => setPage("list")}>取消</button>
            <button
              className="primary"
              disabled={!sharing?.text}
              onClick={() => act("share", grant, true)}
            >
              确认共享文字
            </button>
          </div>
        </section>
      ) : page === "storage" ? (
        <section className="empty storage">
          <h2>
            {data.persistent
              ? "关闭保存并移除本地副本？"
              : "将历史保存在这台电脑？"}
          </h2>
          <p>
            {data.persistent
              ? "删除已保存的图文、收藏和向量，撤销所有 MCP 授权。当前历史仍在内存中，退出后清空。"
              : "当前和今后的记录（含原图及识别结果）会写入未加密的 SQLite 数据库。请先移除敏感内容。MCP 默认关闭。"}
          </p>
          <div className="line">
            <button onClick={() => setPage("settings")}>取消</button>
            <button
              className={data.persistent ? "danger" : "primary"}
              onClick={() => act("persist", undefined, !data.persistent)}
            >
              {data.persistent ? "关闭并删除副本" : "确认保存"}
            </button>
          </div>
        </section>
      ) : (
        <section className="empty">
          <h2>清空全部 {data.items.length} 条历史？</h2>
          <p>包含收藏及共享记录。无法撤销，系统剪贴板中的内容会保留。</p>
          <div className="line">
            <button onClick={() => setPage("settings")}>取消</button>
            <button className="danger" onClick={() => act("clear")}>
              确认清空
            </button>
          </div>
        </section>
      )}
    </main>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
