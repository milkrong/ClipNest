export type Category = "all" | "text" | "image" | "shot" | "favorite";
export type Entry = {
  id: number;
  favorite: boolean;
  shared: boolean;
  kind: Exclude<Category, "all" | "favorite">;
  time: number;
  info: string;
  text: string | null;
  thumb: string | null;
};
export type Snapshot = {
  items: Entry[];
  persistent: boolean;
  storage_available: boolean;
  mcp: boolean;
  semantic: boolean;
  pending: number;
  ready: boolean;
  model_dir: string | null;
  model_url: string;
  installing: boolean;
  server: string | null;
  login: boolean;
  remember: boolean;
  recording: boolean;
  edit_after_capture: boolean;
  editing: { id: number; from_history: boolean } | null;
  mac: boolean;
  demo: boolean;
  notice: string;
  conflict: string;
};
export const labels = {
  all: "全部",
  text: "文字",
  image: "图片",
  shot: "截图",
  favorite: "收藏",
};
export function filter(
  items: Entry[],
  category: Category,
  query: string,
  ranked: number[] = [],
) {
  const q = query.trim().toLocaleLowerCase();
  const eligible = items.filter(
    (e) =>
      category === "all" ||
      e.kind === category ||
      (category === "favorite" && e.favorite) ||
      (category === "image" && e.kind === "shot"),
  );
  if (!q) return eligible;
  const literal = eligible.filter(
    (e) =>
      e.text?.toLocaleLowerCase().includes(q) ||
      e.info.includes(q) ||
      labels[e.kind].includes(q),
  );
  const remaining = new Map(eligible.map((e) => [e.id, e]));
  literal.forEach((e) => remaining.delete(e.id));
  for (const id of ranked) {
    const hit = remaining.get(id);
    if (hit) literal.push(hit);
    remaining.delete(id);
  }
  return literal;
}
export function selected(items: Entry[], id?: number, step = 0) {
  let idx = Math.max(
    0,
    items.findIndex((item) => item.id === id),
  );
  return items[Math.min(items.length - 1, Math.max(0, idx + step))];
}
