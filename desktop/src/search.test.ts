import { describe, it, expect } from "vitest";
import { filter, selected, type Entry } from "./search";
const rows: Entry[] = [
  {
    id: 4,
    kind: "shot",
    text: "松林 Pine",
    time: 0,
    info: "800 × 600",
    thumb: null,
  },
  { id: 3, kind: "text", text: "封面", time: 1, info: "2 字", thumb: null },
  { id: 2, kind: "image", text: null, time: 2, info: "910 × 920", thumb: null },
];
describe("键盘与筛选", () => {
  it("图片含截图，截图筛选只返回截图", () => {
    expect(filter(rows, "image", "")).toHaveLength(2);
    expect(filter(rows, "shot", "")).toEqual([rows[0]]);
  });
  it("可搜识别词、尺寸和普通文字", () => {
    expect(filter(rows, "all", " PiNE ")).toEqual([rows[0]]);
    expect(filter(rows, "image", "910")).toEqual([rows[2]]);
    expect(filter(rows, "text", "封面")).toEqual([rows[1]]);
  });
  it("过期选择回落到首条，移动不越界", () => {
    expect(selected(rows, 100)).toBe(rows[0]);
    expect(selected(rows, undefined, 1)).toBe(rows[1]);
    expect(selected(rows, 2, 1)).toBe(rows[2]);
    expect(selected([], 2)).toBeUndefined();
  });
});
