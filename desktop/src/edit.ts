export type Point = { x: number; y: number };
export type Area = Point & { width: number; height: number };
type Ink = { color: string; size: number };
export type Edit =
  | { tool: "crop"; area: Area }
  | { tool: "cover"; area: Area }
  | ({ tool: "pen"; points: Point[] } & Ink)
  | ({ tool: "arrow" | "rect" | "ellipse"; start: Point; end: Point } & Ink)
  | ({ tool: "text"; at: Point; text: string; area: Area } & Ink);
export type Tool = Edit["tool"];
type History = { done: Edit[]; undone: Edit[] };
export const initial: History = { done: [], undone: [] };

export function change(
  state: History,
  action: Edit | "undo" | "redo",
): History {
  const { done, undone } = state;
  if (action === "undo") {
    const last = done.at(-1);
    return last
      ? { done: done.slice(0, -1), undone: [...undone, last] }
      : state;
  }
  if (action === "redo") {
    const next = undone.at(-1);
    return next
      ? { done: [...done, next], undone: undone.slice(0, -1) }
      : state;
  }
  return { done: [...done, action], undone: [] };
}
export function frame(source: Area, edits: Edit[]) {
  return edits.reduce(
    (area, edit) => (edit.tool === "crop" ? edit.area : area),
    source,
  );
}
export function bounds(a: Point, b: Point): Area {
  return {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    width: Math.abs(a.x - b.x),
    height: Math.abs(a.y - b.y),
  };
}
export function point(
  e: Pick<PointerEvent, "clientX" | "clientY">,
  box: Pick<DOMRect, "left" | "top" | "width" | "height">,
  frame: Area,
): Point {
  const pixel = (offset: number, display: number, original: number) =>
    Math.round(Math.max(0, Math.min(1, offset / display)) * original);
  return {
    x: frame.x + pixel(e.clientX - box.left, box.width, frame.width),
    y: frame.y + pixel(e.clientY - box.top, box.height, frame.height),
  };
}
