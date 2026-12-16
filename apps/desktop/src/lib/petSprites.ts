import type { PetMood, PetSheet } from "./types.ts";

const rows: Record<PetMood, string> = {
  idle: "idle",
  working: "running",
  waiting: "waiting",
  celebrating: "jumping",
  failed: "failed",
};

export function spriteCell(sheet: PetSheet, mood: PetMood, elapsedMs: number, reducedMotion: boolean) {
  const animation = sheet.animations[rows[mood]] ?? sheet.animations.idle;
  const fps = mood === "working" ? 11 : 8;
  const index = reducedMotion ? 0 : Math.floor((elapsedMs * fps) / 1000);
  const { row, frames } = animation;

  if (mood === "celebrating" && index >= frames) {
    const idle = sheet.animations.idle;
    return { row: idle.row, column: (index - frames) % idle.frames };
  }
  return { row, column: mood === "failed" ? Math.min(index, frames - 1) : index % frames };
}
