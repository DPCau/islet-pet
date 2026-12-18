import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { DEFAULT_PET, drawBuiltinPet } from "./builtinPets";
import type { PetImage, PetMood } from "./types";

type Job = { type: "pet"; petId: string; name: string; custom: boolean; staticOnly?: boolean } |
  { type: "text"; text: string; width: number; page: number } |
  { type: "rows"; text: string; width: number; countdown?: boolean };
const moods: PetMood[] = ["idle", "working", "waiting", "celebrating", "failed"];
const rows = ["idle", "running", "waiting", "jumping", "failed"];

function context(width: number, height: number) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) throw new Error("Canvas unavailable");
  return ctx;
}

async function deflate(bytes: Uint8Array<ArrayBuffer>): Promise<Uint8Array> {
  const stream = new Blob([bytes]).stream().pipeThrough(new CompressionStream("deflate"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

async function pet(petId: string, displayName: string, custom: boolean, staticOnly: boolean) {
  let sheet: PetImage["sheet"] | undefined;
  let image: HTMLImageElement | undefined;
  if (custom) {
    try {
      const pack = await invoke<PetImage>("get_pet_image", { petId });
      image = new Image();
      image.src = pack.dataUrl;
      await image.decode();
      sheet = pack.sheet;
    } catch { throw new Error("Cannot load the selected pet"); }
  }
  const width = 288, height = 264;
  const ctx = context(width, height);
  const draw = context(240, 260);
  const frames: Uint8Array[] = [];
  const layout = new Uint8Array(10);
  for (const [index, mood] of moods.entries()) {
    const row = sheet?.animations[rows[index]] ?? sheet?.animations.idle;
    const count = staticOnly ? 1 : row?.frames ?? 8;
    const fps = row ? (mood === "working" ? 11 : 8) : 8;
    layout.set([count, fps], index * 2);
    for (let frame = 0; frame < count; ++frame) {
      ctx.clearRect(0, 0, width, height);
      if (sheet && row && image) {
        const scale = Math.min(width / sheet.cellWidth, height / sheet.cellHeight);
        const w = sheet.cellWidth * scale, h = sheet.cellHeight * scale;
        ctx.drawImage(image, frame * sheet.cellWidth, row.row * sheet.cellHeight,
          sheet.cellWidth, sheet.cellHeight, (width - w) / 2, (height - h) / 2, w, h);
      } else {
        drawBuiltinPet(petId, draw, 240, 260, frame / fps, mood, false);
        if (petId === DEFAULT_PET) {
          ctx.drawImage(draw.canvas, 38, 48, 164, 192, 31, 0, 226, 264);
        } else {
          ctx.drawImage(draw.canvas, 0, 18, 240, 240, 16, 4, 256, 256);
        }
      }
      const rgba = ctx.getImageData(0, 0, width, height).data;
      const pixelCount = width * height;
      const pixels = new Uint8Array(pixelCount * 3);
      for (let index = 0; index < pixelCount; ++index) {
        const [r, g, b, a] = [rgba[index * 4], rgba[index * 4 + 1], rgba[index * 4 + 2], rgba[index * 4 + 3]];
        const color = ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3);
        pixels[index * 2] = color & 255;
        pixels[index * 2 + 1] = color >> 8;
        pixels[pixelCount * 2 + index] = a;
      }
      frames.push(await deflate(pixels));
    }
  }
  const name = new TextEncoder().encode(custom ? "custom" : petId);
  const nameWidth = 224, nameHeight = 25;
  const nameContext = context(nameWidth, nameHeight);
  nameContext.font = '18px "PingFang SC", sans-serif';
  nameContext.textBaseline = "middle";
  nameContext.fillStyle = "#fff";
  nameContext.fillText(displayName.replace(/\s+/g, " ").slice(0, 60), 0, 12, nameWidth);
  const nameBitmap = await bitmap(nameContext, nameWidth, nameHeight, false);
  const pack = new Uint8Array(16 + name.length + frames.reduce((sum, frame) => sum + 4 + frame.length, 0) + nameBitmap.length);
  const header = new DataView(pack.buffer);
  header.setUint8(0, 2);
  header.setUint16(1, width, true);
  header.setUint16(3, height, true);
  header.setUint8(5, name.length);
  pack.set(layout, 6);
  pack.set(name, 16);
  let offset = 16 + name.length;
  for (const frame of frames) {
    header.setUint32(offset, frame.length, true);
    pack.set(frame, offset + 4);
    offset += frame.length + 4;
  }
  pack.set(nameBitmap, offset);
  return pack;
}

async function text(content: string, width: number, page: number) {
  const rowsPerPage = 7;
  const lineHeight = 27;
  const ctx = context(width, rowsPerPage * lineHeight);
  ctx.font = '20px "PingFang SC", "Microsoft YaHei", sans-serif';
  ctx.textBaseline = "top";
  ctx.fillStyle = "#fff";
  const lines: string[] = [];
  for (const paragraph of content.split(/\r?\n/)) {
    let line = "";
    for (const character of paragraph) {
      const next = line + character;
      if (line && ctx.measureText(next).width > width - 8) {
        lines.push(line);
        line = character;
      } else line = next;
    }
    lines.push(line);
  }
  const visible = lines.slice(page * rowsPerPage, (page + 1) * rowsPerPage);
  for (const [index, line] of visible.entries()) ctx.fillText(line, 4, index * lineHeight + 2);
  const height = Math.max(1, visible.length) * lineHeight;
  return bitmap(ctx, width, height, lines.length > (page + 1) * rowsPerPage);
}

async function taskRows(content: string, width: number, countdown = false) {
  const lines = content ? content.split("\n") : ["没有待处理请求", ""];
  const height = Math.ceil(lines.length / 2) * 58;
  const ctx = context(width, height);
  ctx.font = '18px "PingFang SC", sans-serif';
  ctx.textBaseline = "middle";
  ctx.fillStyle = "#fff";
  for (const [i, original] of lines.entries()) {
    const characters = Array.from(original).slice(0, 140);
    let shortened = characters.join("") !== original;
    while (characters.length && ctx.measureText(characters.join("") + (shortened ? "…" : "")).width > width - (countdown ? 144 : 68)) {
      characters.pop();
      shortened = true;
    }
    ctx.fillText(characters.join("") + (shortened ? "…" : ""), 14, Math.floor(i / 2) * 58 + 16 + (i % 2) * 23);
  }
  return bitmap(ctx, width, height, false);
}

async function bitmap(ctx: CanvasRenderingContext2D, width: number, height: number, more: boolean) {
  const rgba = ctx.getImageData(0, 0, width, height).data;
  const stride = Math.ceil(width / 8);
  const pixels = new Uint8Array(stride * height);
  for (let y = 0; y < height; ++y) {
    for (let x = 0; x < width; ++x) {
      if (rgba[(y * width + x) * 4 + 3] >= 104) pixels[y * stride + (x >> 3)] |= 0x80 >> (x & 7);
    }
  }
  const compressed = await deflate(pixels);
  const result = new Uint8Array(5 + compressed.length);
  const header = new DataView(result.buffer);
  header.setUint16(0, width, true);
  header.setUint16(2, height, true);
  header.setUint8(4, more ? 1 : 0);
  result.set(compressed, 5);
  return result;
}

export function startBoardRenderer() {
  const jobs = new Set<string>();
  void listen<{ id: string; job: Job }>("islet://board-render", async ({ payload: { id, job } }) => {
    if (jobs.has(id)) return;
    jobs.add(id);
    let data: string | null = null;
    try {
      const bytes = job.type === "pet" ? await pet(job.petId, job.name, job.custom, !!job.staticOnly)
        : job.type === "rows" ? await taskRows(job.text, job.width, job.countdown) : await text(job.text, job.width, job.page);
      let binary = "";
      for (let i = 0; i < bytes.length; i += 16384) binary += String.fromCharCode(...bytes.subarray(i, i + 16384));
      data = btoa(binary);
    } catch {
      // The desktop can retry a failed render while the board keeps its current pet.
    } finally {
      await invoke("board_render_result", { id, data }).catch(() => undefined);
      setTimeout(() => jobs.delete(id), 30_000);
    }
  });
}
