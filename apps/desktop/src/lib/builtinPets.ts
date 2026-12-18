import { drawNori } from "./nori";
import type { PetMood } from "./types";

export const DEFAULT_PET = "iPets-default";
export const ROUND_PET = "iPets-round";

export function drawBuiltinPet(
  id: string, ctx: CanvasRenderingContext2D, width: number, height: number,
  time: number, mood: PetMood, reduced: boolean,
) {
  if (id !== ROUND_PET) {
    drawNori(ctx, width, height, time, mood, reduced);
    return;
  }
  const t = reduced ? 0 : time;
  const bob = mood === "celebrating" ? -18 * Math.abs(Math.sin(t * 5)) :
    Math.sin(t * (mood === "working" ? 6 : 2)) * (mood === "waiting" ? 4 : 2);
  const blink = !reduced && t % 4 > 3.85;
  const eyeHeight = blink ? 4 : mood === "failed" ? 18 : 26;
  ctx.clearRect(0, 0, width, height);
  ctx.save();
  ctx.translate(width / 2, height * 0.87 + bob);
  const scale = Math.min(width / 260, height / 245);
  ctx.scale(scale, scale);
  const panel = (x: number, y: number, w: number, h: number, radius: number, fill: string, border?: string) => {
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, radius);
    ctx.fillStyle = fill;
    ctx.fill();
    if (border) {
      ctx.strokeStyle = border;
      ctx.lineWidth = 1.6;
      ctx.stroke();
    }
  };
  panel(-73, -202, 42, 52, 20, "#35bfa6", "#87ecd4");
  panel(31, -202, 42, 52, 20, "#35bfa6", "#87ecd4");
  panel(-123, -108, 42, 68, 20, "#239d89", "#3cc4ac");
  panel(81, -108, 42, 68, 20, "#239d89", "#3cc4ac");
  panel(-105, -184, 210, 184, 92, "#41cdb0", "#96f6e0");
  panel(-69, -160, 30, 12, 6, "#9cf9e5");
  panel(-58, -80, 116, 64, 32, "#74e2c9");
  panel(-76, -82, 20, 10, 5, "#f48ea3");
  panel(56, -82, 20, 10, 5, "#f48ea3");
  for (const x of [-44, 24]) {
    panel(x, -99 - eyeHeight / 2, 20, eyeHeight, 13, "#112832");
    if (!blink) panel(x + 11, -108, 7, 7, 4, "#f4fffd");
  }
  const mouthHeight = mood === "celebrating" ? 14 : mood === "waiting" ? 11 : 7;
  panel(-12, -81, 24, mouthHeight, 7, "#14514d");
  ctx.restore();
}
