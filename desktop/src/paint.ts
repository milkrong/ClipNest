import { bounds, frame, type Area, type Edit } from "./edit";

function mark(ctx: CanvasRenderingContext2D, edit: Edit) {
  if (edit.tool === "crop") return;
  if (edit.tool === "cover") {
    const { x, y, width, height } = edit.area;
    ctx.fillStyle = "#17191c";
    ctx.fillRect(x, y, width, height);
    return;
  }
  ctx.strokeStyle = ctx.fillStyle = edit.color;
  ctx.lineWidth = edit.size;
  ctx.lineCap = ctx.lineJoin = "round";
  ctx.beginPath();
  if (edit.tool === "text") {
    ctx.font = `bold ${edit.size}px -apple-system, "Segoe UI", "PingFang SC", sans-serif`;
    ctx.textBaseline = "top";
    ctx.strokeStyle = edit.color === "#ffffff" ? "#18212ac9" : "#ffffffdf";
    ctx.lineWidth = Math.max(1, edit.size / 10);
    const { x, y, width, height } = edit.area;
    const inset = Math.min(ctx.lineWidth, width / 4, height / 4);
    const limit = width - inset * 2;
    const measured = ctx.measureText(edit.text);
    const left = Math.max(
      x + inset,
      Math.min(edit.at.x, x + width - measured.width - inset),
    );
    const top = Math.max(
      y + inset,
      Math.min(
        edit.at.y,
        y + height - measured.actualBoundingBoxDescent - inset,
      ),
    );
    ctx.strokeText(edit.text, left, top, limit);
    ctx.fillText(edit.text, left, top, limit);
    return;
  }
  if (edit.tool === "pen") {
    ctx.moveTo(edit.points[0].x, edit.points[0].y);
    for (const p of edit.points) ctx.lineTo(p.x, p.y);
  } else {
    const { start, end } = edit;
    const { x, y, width, height } = bounds(start, end);
    if (edit.tool === "rect") ctx.rect(x, y, width, height);
    if (edit.tool === "ellipse")
      ctx.ellipse(
        x + width / 2,
        y + height / 2,
        width / 2,
        height / 2,
        0,
        0,
        Math.PI * 2,
      );
    if (edit.tool === "arrow") {
      const dx = end.x - start.x,
        dy = end.y - start.y;
      const angle = Math.atan2(dy, dx);
      const length = Math.min(Math.hypot(dx, dy) * 0.48, edit.size * 5);
      ctx.moveTo(start.x, start.y);
      ctx.lineTo(end.x, end.y);
      for (const offset of [-0.52, 0.52]) {
        ctx.moveTo(end.x, end.y);
        ctx.lineTo(
          end.x - length * Math.cos(angle + offset),
          end.y - length * Math.sin(angle + offset),
        );
      }
    }
  }
  ctx.stroke();
}

export function paint(
  canvas: HTMLCanvasElement,
  source: ImageBitmap,
  area: Area,
  edits: Edit[],
  preview?: Edit,
) {
  const ctx = canvas.getContext("2d");
  if (!ctx) throw Error("画布不可用，请缩小图片");
  const { x, y, width, height } = area;
  const sx = canvas.width / width,
    sy = canvas.height / height;
  ctx.setTransform(sx, 0, 0, sy, -x * sx, -y * sy);
  ctx.clearRect(x, y, width, height);
  ctx.drawImage(source, x, y, width, height, x, y, width, height);
  edits.forEach((edit) => mark(ctx, edit));
  if (!preview) return;
  if (preview.tool !== "crop") return mark(ctx, preview);
  const box = preview.area;
  ctx.fillStyle = "rgba(5,17,22,.56)";
  ctx.beginPath();
  ctx.rect(x, y, width, height);
  ctx.rect(box.x, box.y, box.width, box.height);
  ctx.fill("evenodd");
  ctx.lineWidth = 2 / sx;
  ctx.strokeStyle = "#ffffff";
  ctx.strokeRect(box.x, box.y, box.width, box.height);
  ctx.lineWidth = 1 / sx;
  ctx.strokeStyle = "rgba(255,255,255,.65)";
  ctx.beginPath();
  for (const t of [1 / 3, 2 / 3]) {
    ctx.moveTo(box.x + t * box.width, box.y);
    ctx.lineTo(box.x + t * box.width, box.y + box.height);
    ctx.moveTo(box.x, box.y + t * box.height);
    ctx.lineTo(box.x + box.width, box.y + t * box.height);
  }
  ctx.stroke();
}

export async function exportPng(source: ImageBitmap, edits: Edit[]) {
  const canvas = document.createElement("canvas");
  const area = frame(
    { x: 0, y: 0, width: source.width, height: source.height },
    edits,
  );
  canvas.width = area.width;
  canvas.height = area.height;
  try {
    paint(canvas, source, area, edits);
    const blob = await new Promise<Blob | null>((resolve) =>
      canvas.toBlob(resolve, "image/png"),
    );
    if (!blob) throw Error("图片导出失败，请裁切后重试");
    return new Uint8Array(await blob.arrayBuffer());
  } finally {
    canvas.width = canvas.height = 0;
  }
}
