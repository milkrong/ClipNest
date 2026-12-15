export type Category = "all" | "text" | "image" | "shot";
export type Entry = {
  id: number;
  kind: Exclude<Category, "all">;
  time: number;
  info: string;
  text: string | null;
  thumb: string | null;
};
export type Snapshot = {
  items: Entry[];
  login: boolean;
  remember: boolean;
  recording: boolean;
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
};
export function filter(items: Entry[], category: Category, query: string) {
  const q = query.trim().toLocaleLowerCase();
  return items.filter(
    (e) =>
      (category === "all" ||
        e.kind === category ||
        (category === "image" && e.kind === "shot")) &&
      (!q ||
        e.text?.toLocaleLowerCase().includes(q) ||
        e.info.includes(q) ||
        labels[e.kind].includes(q)),
  );
}
export function selected(items: Entry[], id?: number, step = 0) {
  let idx = Math.max(
    0,
    items.findIndex((item) => item.id === id),
  );
  return items[Math.min(items.length - 1, Math.max(0, idx + step))];
}
