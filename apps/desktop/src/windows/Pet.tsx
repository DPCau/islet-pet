import { useTranslation } from "../lib/useLocalization";
import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { api, isTauri, nativeMacWindows } from "../lib/api";
import { DEFAULT_PET, drawBuiltinPet } from "../lib/builtinPets";
import { HOST_LABEL } from "../lib/hostLabels";
import { spriteCell } from "../lib/petSprites";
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

function BuiltinCanvas({ id, mood, reducedMotion }: { id: string; mood: PetMood; reducedMotion: boolean }) {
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
      drawBuiltinPet(id, ctx, 240, 260, (now - start) / 1000, moodRef.current, reducedMotion);
      raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, [id, reducedMotion]);

  return <canvas ref={ref} className="pet-canvas" />;
}

function SpriteCanvas({ image, mood, reducedMotion, onError }: {
  image: PetImage;
  mood: PetMood;
  reducedMotion: boolean;
  onError: () => void;
}) {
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
    let lastMood: PetMood | undefined;
    let lastRow = -1;
    let lastColumn = -1;
    let disposed = false;
    const scale = Math.min(220 / sheet.cellWidth, 238 / sheet.cellHeight);
    const dw = sheet.cellWidth * scale;
    const dh = sheet.cellHeight * scale;

    const draw = (now: number) => {
      if (disposed) return;
      if (lastMood !== moodRef.current) {
        start = now;
        lastMood = moodRef.current;
      }
      const { row, column } = spriteCell(sheet, lastMood, now - start, reducedMotion);
      if (lastRow !== row || lastColumn !== column) {
        ctx.clearRect(0, 0, 240, 260);
        ctx.drawImage(
          img,
          column * sheet.cellWidth,
          row * sheet.cellHeight,
          sheet.cellWidth,
          sheet.cellHeight,
          (240 - dw) / 2,
          252 - dh,
          dw,
          dh,
        );
        lastRow = row;
        lastColumn = column;
      }
      raf = requestAnimationFrame(draw);
    };

    img.onload = () => {
      if (!disposed) raf = requestAnimationFrame(draw);
    };
    img.onerror = () => {
      if (!disposed) onError();
    };
    img.src = image.dataUrl;
    return () => {
      disposed = true;
      cancelAnimationFrame(raf);
    };
  }, [image, reducedMotion, onError]);

  return <canvas ref={ref} className="pet-canvas" />;
}

export function Pet() {
  const { t } = useTranslation();
  const { snapshot } = useSnapshot();
  const { settings } = useSettings();
  const [packs, setPacks] = useState<PetPack[]>([]);
  const [image, setImage] = useState<PetImage | null>(null);
  const [imageError, setImageError] = useState(false);
  const handleImageError = useCallback(() => setImageError(true), []);

  useEffect(() => {
    api.pets().then(setPacks).catch(() => undefined);
  }, []);

  const pack =
    packs.find((candidate) => candidate.id === settings.petId) ??
    packs.find((candidate) => candidate.id === DEFAULT_PET);

  useEffect(() => {
    let disposed = false;
    setImage(null);
    setImageError(false);
    if (!pack || pack.source !== "pack") return;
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
    if (!isTauri() || nativeMacWindows()) return;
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

  const native = nativeMacWindows();
  const [fit, setFit] = useState(1);
  useEffect(() => {
    if (!native) return;
    const resize = () => setFit(Math.min(window.innerWidth / 240, window.innerHeight / 320));
    resize();
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, [native]);
  const mood = snapshot.pet.mood;
  const rawBubble = snapshot.pet.bubble;
  const bubble = rawBubble && (snapshot.pet.bubbleGenerated || (snapshot.pet.host === "codex" && snapshot.activeSessionId === snapshot.demoSessionId) ? t(rawBubble) : rawBubble);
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
      <div
        className={native ? "native-pet-content" : "legacy-pet-content"}
        style={native ? { zoom: fit } : undefined}
      >
        {bubble && (
          <div className={`pet-bubble ${mood === "waiting" ? "waiting" : ""}`}
            style={{ fontSize: settings.petBubbleFontSize }}>
            <span>{bubble}</span>
          </div>
        )}
        <div
          className="pet-stage"
          style={native ? undefined : { transform: `scale(${settings.petScale})`, transformOrigin: "bottom center" }}
        >
          <div onPointerDown={drag} onDoubleClick={() => void api.openSettings()}>
            {pack?.source === "pack" && image && !imageError ? (
              <SpriteCanvas image={image} mood={mood} reducedMotion={reduced} onError={handleImageError} />
            ) : (
              <BuiltinCanvas id={pack?.source === "builtin" ? pack.id : DEFAULT_PET} mood={mood} reducedMotion={reduced} />
            )}
          </div>
          <div className="pet-mood-pill" style={{ fontSize: settings.petStatusFontSize }}>
            <i style={{ background: moodColor(mood) }} />
            <span>{t(MOOD_LABEL[mood])}{snapshot.pet.host && <> · {snapshot.pet.host === "generic" ? t("通用 Agent") : HOST_LABEL[snapshot.pet.host]}</>}</span>
          </div>
        </div>
      </div>
    </div>
  );
}

function moodColor(mood: PetMood): string {
  if (mood === "waiting") return "var(--amber)";
  if (mood === "failed") return "var(--coral)";
  if (mood === "celebrating") return "var(--violet)";
  return "var(--accent)";
}
