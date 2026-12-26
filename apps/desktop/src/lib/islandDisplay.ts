import type { IslandDisplaySettings } from "./types";

export const DEFAULT_ISLAND_TIMING = {
  shrinkDelayMs: 400,
  menuEnterDelayMs: 0,
  menuExitDelayMs: 200,
  menuMoveMs: 240,
};

export function displayWidth(prefs: IslandDisplaySettings) {
  return {
    adaptive: prefs.adaptiveWidth ?? (prefs.width == null),
    min: prefs.minWidth ?? 144,
    max: prefs.maxWidth ?? 280,
  };
}

export type DisplaySlider = Exclude<keyof IslandDisplaySettings, "visible" | "expandMode" | "adaptiveWidth">;

// Both width sliders share the same ruler. Move the other endpoint only
// when the user drags through it, and persist both changes atomically.
export function displaySliderPatch(prefs: IslandDisplaySettings, field: DisplaySlider, value: number): IslandDisplaySettings {
  const { min, max } = displayWidth(prefs);
  if ((field === "minWidth" && value > max) || (field === "maxWidth" && value < min)) {
    return { minWidth: value, maxWidth: value };
  }
  return { [field]: value };
}

// Match the native geometry reset while queued edits are still in flight.
export function resetDisplayGeometry(prefs: IslandDisplaySettings): IslandDisplaySettings {
  const { visible, expandMode, shrinkDelayMs, menuEnterDelayMs, menuExitDelayMs, menuMoveMs } = prefs;
  return { visible, expandMode, shrinkDelayMs, menuEnterDelayMs, menuExitDelayMs, menuMoveMs };
}
