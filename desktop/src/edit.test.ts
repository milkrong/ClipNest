import { describe, expect, it } from "vitest";
import { bounds, change, frame, initial, point, type Edit } from "./edit";

const source = { x: 0, y: 0, width: 2400, height: 1200 };
const crop: Edit = {
  tool: "crop",
  area: { x: 200, y: 100, width: 1200, height: 600 },
};
const arrow: Edit = {
  tool: "arrow",
  start: { x: 200, y: 300 },
  end: { x: 600, y: 400 },
  color: "#f00",
  size: 4,
};
describe("截图编辑", () => {
  it("拖动方向不影响原图裁切区域", () => {
    expect(bounds({ x: 1400, y: 100 }, { x: 200, y: 700 })).toEqual(crop.area);
  });
  it("缩放和滚动后，第二次裁切仍使用原图坐标，越界时截断", () => {
    const box = { left: -80, top: 20, width: 600, height: 300 };
    const start = point({ clientX: 70, clientY: 70 }, box, crop.area);
    const end = point({ clientX: 950, clientY: 500 }, box, crop.area);
    expect(start).toEqual({ x: 500, y: 200 });
    expect(end).toEqual({ x: 1400, y: 700 });
    expect(bounds(start, end)).toEqual({
      x: 500,
      y: 200,
      width: 900,
      height: 500,
    });
  });
  it("撤销和重做裁切不改变原有标注", () => {
    const history = change(change(initial, arrow), crop);
    expect(frame(source, history.done)).toEqual(crop.area);
    const undo = change(history, "undo");
    expect(frame(source, undo.done)).toEqual(source);
    expect(undo.done).toEqual([arrow]);
    expect(change(undo, "redo")).toEqual(history);
  });
  it("撤销后新增标注会清除旧的重做分支", () => {
    const next = change(change(change(initial, crop), "undo"), arrow);
    expect(change(next, "redo").done).toEqual([arrow]);
    expect(change(initial, "undo")).toEqual(initial);
  });
});
