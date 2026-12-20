import { useCallback, useEffect, useRef, useState } from "react";
import { api, onSettings } from "./api";
import { createSettingsUpdates } from "./settingsUpdates";
import { HOST_IDS } from "./hostLabels";
import type { Settings, SettingsPatch } from "./types";

export const DEFAULT_PET_FONTS = { petBubbleFontSize: 11, petStatusFontSize: 8 };

const DEFAULT: Settings = {
  appearance: "auto",
  updateProxy: { mode: "system" },
  updateChannel: "stable",
  autoUpdateCheck: true,
  lastUpdateCheckMs: null,
  dockVisible: true,
  menuBarIcon: false,
  islandEnabled: true,
  petEnabled: true,
  petId: "iPets-default",
  petScale: 1,
  ...DEFAULT_PET_FONTS,
  reducedMotion: false,
  soundEnabled: false,
  islandTopOffset: 8,
  islandDismissMode: "outsideClick",
  islandMotion: "spring",
  islandFollowSystemMotion: true,
  islandDisableMotionOnLowPower: true,
  islandShowAgentIcons: true,
  islandIconHosts: HOST_IDS,
  islandRotationSeconds: 5,
  petX: null,
  petY: null,
  ingressPort: 47321,
  codexAppServerInteractions: false,
};

export function useSettings() {
  const [settings, setSettings] = useState<Settings>(DEFAULT);
  const [ready, setReady] = useState(false);
  const updates = useRef<ReturnType<typeof createSettingsUpdates> | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    const current = createSettingsUpdates(DEFAULT, api.saveSettings, (next) => {
      if (!disposed) setSettings(next);
    });
    updates.current = current;
    void (async () => {
      try {
        unlisten = await onSettings(current.receive);
      } catch {
        // The initial read still works without live updates.
      }
      if (disposed) {
        unlisten?.();
        return;
      }
      try {
        current.receive(await api.settings());
      } catch {
        // Leave defaults available if the read fails.
      } finally {
        if (!disposed) setReady(true);
      }
    })();
    return () => {
      disposed = true;
      updates.current = null;
      unlisten?.();
    };
  }, []);

  const save = useCallback(async (patch: SettingsPatch) => {
    if (!updates.current) throw new Error("设置尚未就绪");
    await updates.current.save(patch);
  }, []);

  return { settings, ready, save };
}
