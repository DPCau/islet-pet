import { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { api, isTauri } from "../lib/api";
import { drawNori } from "../lib/nori";
import { useSettings } from "../lib/useSettings";
import { useSnapshot } from "../lib/useSnapshot";
import type { PetImage, PetMood, PetPack } from "../lib/types";

const MOOD_LABEL: Record<PetMood, string> = {
  idle: "发呆",
  working: "忙碌",
  waiting: "等你",
  celebrating: "开心",
  failed: "沮丧",
};

const SPRITE_ROWS: Array<{ mood: PetMood; row: string }> = [
  { mood: "idle", row: "idle" },
  { mood: "working", row: "running" },
  { mood: "waiting", row: "waiting" },
  { mood: "celebrating", row: "jumping" },
  { mood: "failed", row: "failed" },
];

function rowFor(mood: PetMood): string {
  return SPRITE_ROWS.find((entry) => entry.mood === mood)?.row ?? "idle";
}

function NoriCanvas({ mood, reducedMotion }: { mood: PetMood; reducedMotion: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const moodRef = useRef(mood);
  moodRef.current = mood;

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = 240 * dpr;
    canvas.height = 260 * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    let raf = 0;
    const start = performance.now();
    const frame = (now: number) => {
      drawNori(ctx, 240, 260, (now - start) / 1000, moodRef.current, reducedMotion);
      raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, [reducedMotion]);

  return <canvas ref={ref} className="pet-canvas" />;
}

function SpriteCanvas({ image, mood, reducedMotion }: { image: PetImage; mood: PetMood; reducedMotion: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const moodRef = useRef(mood);
  moodRef.current = mood;

  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = 240 * dpr;
    canvas.height = 260 * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.imageSmoothingEnabled = true;

    const { sheet } = image;
    const img = new Image();
    let raf = 0;
    let start = 0;
    let disposed = false;

    const draw = (now: number) => {
      if (disposed) return;
      if (!start) start = now;
      const rowName = rowFor(moodRef.current);
      const row = Object.keys(sheet.frames).indexOf(rowName);
      const frames = sheet.frames[rowName] ?? 6;
      const fps = reducedMotion ? 1 : moodRef.current === "working" ? 11 : 8;
      const frame = Math.floor(((now - start) / 1000) * fps) % Math.max(1, frames);
      const sx = frame * sheet.cellWidth;
      const sy = Math.max(0, row) * sheet.cellHeight;
      const scale = Math.min(220 / sheet.cellWidth, 238 / sheet.cellHeight);
      const dw = sheet.cellWidth * scale;
      const dh = sheet.cellHeight * scale;
      ctx.clearRect(0, 0, 240, 260);
      ctx.drawImage(
        img,
        sx,
        sy,
        sheet.cellWidth,
        sheet.cellHeight,
        (240 - dw) / 2,
        252 - dh,
        dw,
        dh,
      );
      raf = requestAnimationFrame(draw);
    };

    img.onload = () => {
      if (!disposed) raf = requestAnimationFrame(draw);
    };
    img.src = image.dataUrl;
    return () => {
      disposed = true;
      cancelAnimationFrame(raf);
    };
  }, [image, reducedMotion]);

  return <canvas ref={ref} className="pet-canvas" />;
}

export function Pet() {
  const { snapshot } = useSnapshot();
  const { settings } = useSettings();
  const [packs, setPacks] = useState<PetPack[]>([]);
  const [image, setImage] = useState<PetImage | null>(null);
  const [imageError, setImageError] = useState(false);

  useEffect(() => {
    api.pets().then(setPacks).catch(() => undefined);
  }, []);

  const pack =
    packs.find((candidate) => candidate.id === settings.petId) ??
    packs.find((candidate) => candidate.id === "nori");

  useEffect(() => {
    let disposed = false;
    setImage(null);
    setImageError(false);
    if (!pack || pack.source !== "codex") return;
    api
      .petImage(pack.id)
      .then((loaded) => {
        if (!disposed) setImage(loaded);
      })
      .catch(() => {
        if (!disposed) setImageError(true);
      });
    return () => {
      disposed = true;
    };
  }, [pack?.id, pack?.source]);

  useEffect(() => {
    if (!isTauri()) return;
    const windowHandle = getCurrentWindow();
    let unlisten: UnlistenFn | undefined;
    let timer: number | undefined;
    let disposed = false;
    windowHandle
      .onMoved(({ payload }) => {
        window.clearTimeout(timer);
        const dpr = window.devicePixelRatio || 1;
        timer = window.setTimeout(() => {
          void api
            .savePetPosition(payload.x / dpr, payload.y / dpr)
            .catch(() => undefined);
        }, 420);
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
      window.clearTimeout(timer);
    };
  }, []);

  const mood = snapshot.pet.mood;
  const bubble = snapshot.pet.bubble;
  const reduced =
    settings.reducedMotion ||
    (typeof window !== "undefined" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches);

  const drag = (event: React.PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 || !isTauri()) return;
    event.preventDefault();
    void api.startPetDrag().catch(() => undefined);
  };

  return (
    <div className="pet-window">
      {bubble && (
        <div className={`pet-bubble ${mood === "waiting" ? "waiting" : ""}`}>{bubble}</div>
      )}
      <div
        className="pet-stage"
        style={{ transform: `scale(${settings.petScale})`, transformOrigin: "bottom center" }}
      >
        <div onPointerDown={drag} onDoubleClick={() => void api.openSettings()}>
          {pack?.source === "codex" && image && !imageError ? (
            <SpriteCanvas image={image} mood={mood} reducedMotion={reduced} />
          ) : (
            <NoriCanvas mood={mood} reducedMotion={reduced} />
          )}
        </div>
        <div className="pet-mood-pill">
          <i style={{ background: moodColor(mood) }} />
          {MOOD_LABEL[mood]}
          {snapshot.pet.host ? ` · ${snapshot.pet.host}` : ""}
        </div>
      </div>
    </div>
  );
}

function moodColor(mood: PetMood): string {
  if (mood === "waiting") return "var(--amber)";
  if (mood === "failed") return "var(--coral)";
  if (mood === "celebrating") return "var(--violet)";
  return "var(--mint)";
}
