import type { PetMood } from "./types";

/**
 * Nori, the built-in companion: an original mint sea-spirit drawn procedurally.
 * No external art assets, no sprite sheet required.
 */
export function drawNori(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  time: number,
  mood: PetMood,
  reducedMotion: boolean,
) {
  const t = reducedMotion ? 0 : time;
  const cx = width / 2;
  const baseY = height - 34;
  let bob = 0;
  let jump = 0;
  let squash = 1;
  let droop = 0;

  if (mood === "idle") bob = Math.sin(t * 1.55) * 2.4;
  if (mood === "working") bob = Math.sin(t * 6.2) * 1.5;
  if (mood === "waiting") bob = -Math.abs(Math.sin(t * 2.7)) * 7;
  if (mood === "celebrating") {
    jump = Math.abs(Math.sin(t * 4.2)) * 36;
    squash = 1 + Math.sin(t * 4.2) * 0.03;
  }
  if (mood === "failed") {
    droop = 6;
    bob = Math.sin(t * 1.2) * 0.8;
  }

  const cy = baseY - 74 + bob + droop - jump;
  const rx = 55;
  const ry = 54;

  ctx.save();
  ctx.clearRect(0, 0, width, height);

  // Ground shadow
  const shadowScale = 1 - jump / 120;
  const shadow = ctx.createRadialGradient(cx, baseY + 4, 2, cx, baseY + 4, 58 * shadowScale);
  shadow.addColorStop(0, "rgba(0,0,0,0.34)");
  shadow.addColorStop(1, "rgba(0,0,0,0)");
  ctx.fillStyle = shadow;
  ctx.beginPath();
  ctx.ellipse(cx, baseY + 4, 58 * shadowScale, 12 * shadowScale, 0, 0, Math.PI * 2);
  ctx.fill();

  ctx.translate(cx, cy);
  ctx.scale(squash, 2 - squash);

  // Back fin / tail
  ctx.save();
  ctx.translate(0, ry * 0.95);
  ctx.rotate(Math.sin(t * 1.8) * 0.08);
  const tail = ctx.createLinearGradient(0, 0, 0, 32);
  tail.addColorStop(0, "#3fc9ad");
  tail.addColorStop(1, "#177d6d");
  ctx.fillStyle = tail;
  ctx.beginPath();
  ctx.moveTo(-15, 0);
  ctx.quadraticCurveTo(-22, 24, 0, 30);
  ctx.quadraticCurveTo(22, 24, 15, 0);
  ctx.closePath();
  ctx.fill();
  ctx.restore();

  // Ear frills
  drawFrill(ctx, -rx * 0.54, -ry * 0.72, -1, t, mood);
  drawFrill(ctx, rx * 0.54, -ry * 0.72, 1, t, mood);

  // Body
  const body = ctx.createLinearGradient(-rx * 0.5, -ry, rx * 0.7, ry);
  body.addColorStop(0, "#c9ffef");
  body.addColorStop(0.35, "#8ff3d8");
  body.addColorStop(0.75, "#48cbb0");
  body.addColorStop(1, "#219d87");
  ctx.fillStyle = body;
  ctx.strokeStyle = "rgba(206,255,241,0.55)";
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.moveTo(0, -ry);
  ctx.bezierCurveTo(rx * 0.96, -ry * 0.96, rx * 1.03, ry * 0.3, rx * 0.55, ry * 0.9);
  ctx.bezierCurveTo(rx * 0.22, ry * 1.13, -rx * 0.22, ry * 1.13, -rx * 0.55, ry * 0.9);
  ctx.bezierCurveTo(-rx * 1.03, ry * 0.3, -rx * 0.96, -ry * 0.96, 0, -ry);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  // Belly
  const belly = ctx.createRadialGradient(-8, 22, 2, 0, 26, 40);
  belly.addColorStop(0, "rgba(234,255,248,0.85)");
  belly.addColorStop(1, "rgba(234,255,248,0.08)");
  ctx.fillStyle = belly;
  ctx.beginPath();
  ctx.ellipse(0, 24, 30, 27, 0, 0, Math.PI * 2);
  ctx.fill();

  // Side fins
  drawFin(ctx, -rx * 0.94, 16, -1, t, mood);
  drawFin(ctx, rx * 0.94, 16, 1, t, mood);

  // Cheeks
  ctx.fillStyle = "rgba(255,139,143,0.32)";
  ctx.beginPath();
  ctx.ellipse(-32, 16, 8.5, 5.2, -0.12, 0, Math.PI * 2);
  ctx.ellipse(32, 16, 8.5, 5.2, 0.12, 0, Math.PI * 2);
  ctx.fill();

  drawFace(ctx, t, mood);

  if (mood === "working") drawWorkSparks(ctx, t);
  if (mood === "waiting") drawWaitingDots(ctx, t);
  if (mood === "celebrating") drawConfetti(ctx, t);
  if (mood === "failed") drawFailureMark(ctx);

  ctx.restore();
}

function drawFrill(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  dir: number,
  t: number,
  mood: PetMood,
) {
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(dir * (0.5 + Math.sin(t * 2 + dir) * 0.05));
  const gradient = ctx.createLinearGradient(0, 0, dir * 22, -16);
  gradient.addColorStop(0, "#6fe6cf");
  gradient.addColorStop(1, "#2aa38c");
  ctx.fillStyle = gradient;
  const droop = mood === "failed" ? 0.3 : 0;
  ctx.beginPath();
  ctx.moveTo(0, 0);
  ctx.quadraticCurveTo(dir * 15, -9 + droop * 10, dir * 23, 2 + droop * 12);
  ctx.quadraticCurveTo(dir * 13, 7 + droop * 4, 0, 8);
  ctx.closePath();
  ctx.fill();
  ctx.restore();
}

function drawFin(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  dir: number,
  t: number,
  mood: PetMood,
) {
  const speed = mood === "working" ? 9 : 2.2;
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(dir * (0.35 + Math.sin(t * speed + dir) * 0.16));
  const gradient = ctx.createLinearGradient(0, 0, dir * 20, 14);
  gradient.addColorStop(0, "#7aead1");
  gradient.addColorStop(1, "#258f7d");
  ctx.fillStyle = gradient;
  ctx.beginPath();
  ctx.moveTo(0, -7);
  ctx.quadraticCurveTo(dir * 20, 0, dir * 9, 16);
  ctx.quadraticCurveTo(dir * 2, 8, 0, 8);
  ctx.closePath();
  ctx.fill();
  ctx.restore();
}

function drawFace(ctx: CanvasRenderingContext2D, t: number, mood: PetMood) {
  const blinkPhase = t % 4.6;
  const blink = blinkPhase > 4.38 ? 0.12 : 1;

  if (mood === "failed") {
    ctx.strokeStyle = "#173c35";
    ctx.lineWidth = 2.6;
    ctx.lineCap = "round";
    for (const x of [-18, 18]) {
      ctx.beginPath();
      ctx.moveTo(x - 6, -14);
      ctx.lineTo(x + 6, -2);
      ctx.moveTo(x + 6, -14);
      ctx.lineTo(x - 6, -2);
      ctx.stroke();
    }
  } else {
    for (const x of [-18, 18]) {
      ctx.save();
      ctx.translate(x, -6);
      ctx.scale(1, blink);
      const eye = ctx.createRadialGradient(-2.5, -3.5, 1, 0, 0, 11);
      eye.addColorStop(0, "#2f6a60");
      eye.addColorStop(0.55, "#0d2f29");
      eye.addColorStop(1, "#061d19");
      ctx.fillStyle = eye;
      ctx.beginPath();
      ctx.ellipse(0, 0, 8.6, 10.6, 0, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = "rgba(255,255,255,0.92)";
      ctx.beginPath();
      ctx.ellipse(-2.8, -4, 2.7, 3.1, -0.3, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = "rgba(255,255,255,0.55)";
      ctx.beginPath();
      ctx.arc(2.8, 3.6, 1.2, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }
  }

  ctx.strokeStyle = "#173c35";
  ctx.lineWidth = 2.1;
  ctx.lineCap = "round";
  if (mood === "celebrating" || mood === "working") {
    ctx.beginPath();
    ctx.arc(0, 15, 5.4, 0.12 * Math.PI, 0.88 * Math.PI);
    ctx.stroke();
  } else if (mood === "failed") {
    ctx.beginPath();
    ctx.arc(0, 23, 6.2, 1.15 * Math.PI, 1.85 * Math.PI);
    ctx.stroke();
  } else if (mood === "waiting") {
    ctx.fillStyle = "#173c35";
    ctx.beginPath();
    ctx.ellipse(0, 17, 3.1, 3.6, 0, 0, Math.PI * 2);
    ctx.fill();
  } else {
    ctx.beginPath();
    ctx.arc(0, 13, 4.6, 0.15 * Math.PI, 0.85 * Math.PI);
    ctx.stroke();
  }
}

function drawWorkSparks(ctx: CanvasRenderingContext2D, t: number) {
  ctx.save();
  for (let index = 0; index < 5; index += 1) {
    const angle = t * 1.6 + index * 1.26;
    const radius = 74 + Math.sin(t * 2 + index) * 6;
    const x = Math.cos(angle) * radius;
    const y = Math.sin(angle) * radius * 0.62 - 6;
    ctx.globalAlpha = 0.45 + Math.sin(t * 3 + index) * 0.25;
    ctx.fillStyle = index % 2 === 0 ? "#c8fff0" : "#ffd18a";
    ctx.beginPath();
    ctx.arc(x, y, 2.1 + (index % 2), 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.restore();
}

function drawWaitingDots(ctx: CanvasRenderingContext2D, t: number) {
  ctx.save();
  ctx.fillStyle = "rgba(255,209,138,0.9)";
  for (let index = 0; index < 3; index += 1) {
    const phase = (t * 2.1 + index * 0.34) % 1;
    const alpha = phase < 0.5 ? phase * 2 : (1 - phase) * 2;
    ctx.globalAlpha = Math.max(0.12, alpha);
    ctx.beginPath();
    ctx.arc(-12 + index * 12, -78 - Math.sin(t * 2 + index) * 4, 3, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.restore();
}

function drawConfetti(ctx: CanvasRenderingContext2D, t: number) {
  const colors = ["#ffd18a", "#ff8d7a", "#b8a8ff", "#c2ffe9"];
  ctx.save();
  for (let index = 0; index < 14; index += 1) {
    const seed = index * 12.9898;
    const speed = 38 + (index % 5) * 9;
    const y = -72 - ((t * speed + seed * 13) % 120);
    const x = Math.sin(seed + t * 1.4) * 82;
    ctx.save();
    ctx.translate(x, y);
    ctx.rotate(seed + t * 2);
    ctx.fillStyle = colors[index % colors.length];
    ctx.globalAlpha = 0.75;
    ctx.fillRect(-2.5, -2.5, 5.2, 5.2);
    ctx.restore();
  }
  ctx.restore();
}

function drawFailureMark(ctx: CanvasRenderingContext2D) {
  ctx.save();
  ctx.strokeStyle = "rgba(255,141,122,0.9)";
  ctx.lineWidth = 2;
  ctx.lineCap = "round";
  const y = -76;
  ctx.beginPath();
  ctx.moveTo(-7, y - 5);
  ctx.lineTo(7, y + 5);
  ctx.moveTo(7, y - 5);
  ctx.lineTo(-7, y + 5);
  ctx.stroke();
  ctx.restore();
}
