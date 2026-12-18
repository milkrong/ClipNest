import {
  useEffect,
  useLayoutEffect,
  useReducer,
  useRef,
  useState,
  type PointerEvent,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowUpRight,
  Check,
  Circle,
  Copy,
  Crop,
  Minus,
  Pencil,
  Plus,
  Redo2,
  Square,
  SquareDashed,
  Type,
  Undo2,
  X,
} from "lucide-react";
import {
  bounds,
  change,
  frame,
  initial,
  point,
  type Edit,
  type Point,
  type Tool,
} from "./edit";
import { exportPng, paint } from "./paint";
import "./editor.css";

const tools = {
  arrow: ["箭头", ArrowUpRight],
  rect: ["矩形", Square],
  ellipse: ["椭圆", Circle],
  pen: ["画笔", Pencil],
  text: ["文字", Type],
  cover: ["遮挡", SquareDashed],
  crop: ["裁切", Crop],
} as const;
const colors = {
  红色: "#ed3946",
  橙色: "#ffae16",
  绿色: "#00a570",
  蓝色: "#2676f5",
  黑色: "#17191c",
  白色: "#ffffff",
};
type Props = {
  id: number;
  demo: boolean;
  recording: boolean;
  onExit: (copied: boolean) => void;
};
type Drag = { id: number; start: Point; points: Point[] };
type Label = { at: Point; text: string };
const sizes = [0.6, 1, 1.7];

export function Editor({ id, demo, recording, onExit }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const drag = useRef<Drag | null>(null);
  const [image, setImage] = useState<ImageBitmap>();
  const [viewport, setViewport] = useState({ width: 1, height: 1 });
  const [zoom, setZoom] = useState(1);
  const [history, dispatch] = useReducer(change, initial);
  const [tool, setTool] = useState<Tool>("arrow");
  const [color, setColor] = useState(colors.红色);
  const [weight, setWeight] = useState(1);
  const [label, setLabel] = useState<Label>();
  const [selection, setSelection] = useState<Extract<Edit, { tool: "crop" }>>();
  const [sketch, setSketch] = useState<Edit>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    let disposed = false;
    let bitmap: ImageBitmap | undefined;
    invoke<ArrayBuffer>("edit_source", { id })
      .then((data) =>
        createImageBitmap(new Blob([data], { type: "image/png" })),
      )
      .then((src) => {
        if (disposed) src.close();
        else {
          bitmap = src;
          setImage(src);
        }
      })
      .catch(() => {
        if (!disposed) setError("无法读取图片，请取消后重试");
      });
    return () => {
      disposed = true;
      bitmap?.close();
    };
  }, [id]);
  useLayoutEffect(() => {
    const observer = new ResizeObserver(([entry]) =>
      setViewport(entry.contentRect),
    );
    observer.observe(stage.current!);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (confirm) dialog.current?.showModal();
  }, [confirm]);
  const source = {
    x: 0,
    y: 0,
    width: image?.width || 1,
    height: image?.height || 1,
  };
  const area = frame(source, history.done);
  const fit = Math.min(
    viewport.width / area.width,
    viewport.height / area.height,
    2,
  );
  const scale = fit * zoom;
  const width = Math.max(1, Math.floor(area.width * scale));
  const height = Math.max(1, Math.floor(area.height * scale));
  const density = Math.min(
    window.devicePixelRatio,
    Math.sqrt(8_000_000 / (width * height)),
    8192 / Math.max(width, height),
  );
  const unit = Math.max(1, Math.max(area.width, area.height) / 340);
  const size = Math.max(1, Math.round(unit * sizes[weight]));
  const pending: Edit | undefined = label?.text.trim()
    ? {
        tool: "text",
        ...label,
        area,
        size: Math.max(10, Math.round(8 * unit * sizes[weight])),
        color,
      }
    : selection;
  const preview = sketch || pending;
  const dimensions = preview?.tool === "crop" ? preview.area : area;
  useLayoutEffect(() => {
    if (!image || !canvas.current) return;
    const target = canvas.current;
    const tick = requestAnimationFrame(() => {
      try {
        paint(target, image, area, history.done, preview);
      } catch {
        setError("画布不可用，请重试");
      }
    });
    return () => cancelAnimationFrame(tick);
  });
  function clearPending() {
    setLabel(undefined);
    setSelection(undefined);
    setSketch(undefined);
    drag.current = null;
  }
  function apply() {
    if (pending) dispatch(pending);
    if (pending?.tool === "crop") setZoom(1);
    clearPending();
  }
  function choose(next: Tool) {
    if (pending) apply();
    else clearPending();
    setTool(next);
    setError("");
  }
  function undo() {
    if (label || selection || sketch) clearPending();
    else dispatch("undo");
  }
  function locate(e: PointerEvent<HTMLCanvasElement>) {
    return point(e, e.currentTarget.getBoundingClientRect(), area);
  }
  function start(e: PointerEvent<HTMLCanvasElement>) {
    if (busy || e.button !== 0 || drag.current) return;
    e.preventDefault();
    setError("");
    const start = locate(e);
    if (tool === "text") {
      setLabel({ at: start, text: label?.text || "" });
      requestAnimationFrame(() => field.current?.focus());
      return;
    }
    e.currentTarget.focus({ preventScroll: true });
    if (e.isTrusted) e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { id: e.pointerId, start, points: [start] };
  }
  function draw(e: PointerEvent<HTMLCanvasElement>, endStroke: boolean) {
    const active = drag.current;
    if (!active || active.id !== e.pointerId || tool === "text") return;
    const end = locate(e);
    const { start, points } = active;
    const box = bounds(start, end);
    let edit: Edit | undefined;
    if (tool === "pen") {
      points.push(end);
      edit = { tool, points, color, size };
    } else if (tool === "crop" || tool === "cover") {
      if (box.width && box.height) edit = { tool, area: box };
    } else if (
      tool === "arrow" ? box.width || box.height : box.width && box.height
    ) {
      edit = { tool, start, end, color, size };
    }
    if (!endStroke) {
      setSketch(edit);
      return;
    }
    drag.current = null;
    setSketch(undefined);
    if (edit?.tool === "crop") setSelection(edit);
    else if (edit) dispatch(edit);
  }
  async function exit() {
    setBusy(true);
    try {
      await invoke("perform", { op: "cancel_edit", id });
      onExit(false);
    } catch (e) {
      setError(String(e));
      setBusy(false);
      setConfirm(false);
    }
  }
  function cancel() {
    if (busy || confirm) return;
    if (history.done.length || pending) setConfirm(true);
    else void exit();
  }
  async function copy() {
    if (!image || busy || drag.current) return;
    setBusy(true);
    try {
      const edits = pending ? [...history.done, pending] : history.done;
      const data = edits.length
        ? await exportPng(image, edits)
        : { original: true };
      await invoke("commit_edit", data, {
        headers: { "x-edit-id": String(id) },
      });
      onExit(true);
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }
  const closeHandler = useRef(cancel);
  useLayoutEffect(() => {
    closeHandler.current = cancel;
  });
  useEffect(() => {
    const unlisten = listen("close-editor", () => closeHandler.current());
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, []);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (busy || confirm || e.isComposing || e.keyCode === 229) return;
      const typing = e.target === field.current;
      if (e.key === "Escape") {
        e.preventDefault();
        if (label || selection || drag.current) clearPending();
        else cancel();
      } else if (
        e.key === "Enter" &&
        !e.repeat &&
        (typing ||
          !(e.target instanceof HTMLButtonElement) ||
          e.metaKey ||
          e.ctrlKey)
      ) {
        e.preventDefault();
        if ((label || selection) && !e.metaKey && !e.ctrlKey) apply();
        else void copy();
      } else if (
        !typing &&
        (e.metaKey || e.ctrlKey) &&
        e.key.toLowerCase() === "z"
      ) {
        e.preventDefault();
        if (e.shiftKey && !pending) dispatch("redo");
        else if (!e.shiftKey) undo();
      }
    }
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  });
  return (
    <main className="editor" aria-label="图片编辑">
      <header role="toolbar" aria-label="标注工具">
        {(Object.keys(tools) as Tool[]).map((key) => {
          const [name, Icon] = tools[key];
          return (
            <button
              key={key}
              aria-pressed={tool === key}
              disabled={busy}
              title={name}
              aria-label={name}
              onClick={() => choose(key)}
            >
              <Icon />
              <span>{name}</span>
            </button>
          );
        })}
        <span className="spacer" />
        <button
          title="撤销"
          aria-label="撤销"
          disabled={busy || (!history.done.length && !label && !selection)}
          onClick={undo}
        >
          <Undo2 />
        </button>
        <button
          title="重做"
          aria-label="重做"
          disabled={busy || !history.undone.length || !!pending}
          onClick={() => dispatch("redo")}
        >
          <Redo2 />
        </button>
      </header>
      <div className="options">
        {label ? (
          <>
            <input
              ref={field}
              type="text"
              placeholder="输入文字，点图调整位置"
              aria-label="标注文字"
              maxLength={200}
              value={label.text}
              onChange={(e) => setLabel({ ...label, text: e.target.value })}
            />
            <button title="取消文字" onClick={clearPending}>
              <X />
            </button>
            <button className="apply" disabled={!pending} onClick={apply}>
              <Check />
              添加
            </button>
          </>
        ) : tool === "crop" ? (
          <>
            <span>拖动框选保留范围</span>
            {selection && (
              <>
                <button onClick={clearPending}>重选</button>
                <button className="apply" onClick={apply}>
                  <Check />
                  应用裁切
                </button>
              </>
            )}
          </>
        ) : tool === "cover" ? (
          <span>拖动添加不透明色块，遮挡隐私信息</span>
        ) : (
          <>
            <div className="swatches">
              {Object.entries(colors).map(([name, hex]) => (
                <button
                  key={name}
                  title={name}
                  aria-label={name}
                  aria-pressed={color === hex}
                  onClick={() => setColor(hex)}
                >
                  <i style={{ background: hex }} />
                </button>
              ))}
            </div>
            <div className="weights">
              {sizes.map((n, i) => (
                <button
                  key={i}
                  title={["小", "中", "大"][i]}
                  aria-pressed={weight === i}
                  onClick={() => setWeight(i)}
                >
                  <i style={{ width: 6 * n, height: 6 * n }} />
                </button>
              ))}
            </div>
            <span>{tool === "text" ? "点击图片添加文字" : tools[tool][0]}</span>
          </>
        )}
        <span className="spacer" />
        <small>
          {dimensions.width} × {dimensions.height}
        </small>
      </div>
      {error && <div role="alert">{error}</div>}
      <div ref={stage} className="stage">
        {image ? (
          <canvas
            aria-label="编辑画布"
            tabIndex={-1}
            ref={canvas}
            style={{
              width,
              height,
              cursor: tool === "text" ? "text" : "crosshair",
            }}
            width={Math.max(1, Math.round(width * density))}
            height={Math.max(1, Math.round(height * density))}
            onPointerDown={start}
            onPointerMove={(e) => draw(e, false)}
            onPointerUp={(e) => draw(e, true)}
            onPointerCancel={clearPending}
            onLostPointerCapture={() => {
              drag.current = null;
              setSketch(undefined);
            }}
          />
        ) : (
          !error && "正在载入原图…"
        )}
      </div>
      <footer>
        <button
          className="icon"
          title="缩小"
          disabled={zoom <= 1}
          onClick={() => setZoom(Math.max(1, zoom / 1.5))}
        >
          <Minus />
        </button>
        <button className="fit" title="适应窗口" onClick={() => setZoom(1)}>
          {Math.round(scale * 100)}%
        </button>
        <button
          className="icon"
          title="放大"
          disabled={zoom >= 6}
          onClick={() => setZoom(Math.min(6, zoom * 1.5))}
        >
          <Plus />
        </button>
        <span className="spacer" />
        <small>{demo ? "演示模式" : recording ? "复制后记录" : "仅复制"}</small>
        <button disabled={busy} onClick={cancel}>
          取消
        </button>
        <button className="primary" disabled={busy || !image} onClick={copy}>
          <Copy />
          {busy ? "处理中…" : demo ? "完成演示" : "完成并复制"}
          <kbd>↵</kbd>
        </button>
      </footer>
      {confirm && (
        <dialog ref={dialog} onCancel={() => setConfirm(false)}>
          <h2>放弃本次编辑？</h2>
          <p>未复制的标注和裁切将丢失。</p>
          <div className="line">
            <button className="primary" onClick={() => setConfirm(false)}>
              继续编辑
            </button>
            <button className="danger" disabled={busy} onClick={exit}>
              放弃编辑
            </button>
          </div>
        </dialog>
      )}
    </main>
  );
}
