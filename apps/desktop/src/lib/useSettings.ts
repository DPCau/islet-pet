import { useCallback, useEffect, useState } from "react";
import { api, onSettings } from "./api";
import type { Settings } from "./types";

const DEFAULT: Settings = {
  islandEnabled: true,
  petEnabled: true,
  petId: "nori",
  petScale: 1,
  reducedMotion: false,
  soundEnabled: false,
  islandTopOffset: 8,
  petX: null,
  petY: null,
  ingressPort: 47321,
};

export function useSettings() {
  const [settings, setSettings] = useState<Settings>(DEFAULT);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    api
      .settings()
      .then((next) => {
        if (!disposed) setSettings(next);
      })
      .catch((e) => setError(String(e)))
      .finally(() => {
        if (!disposed) setReady(true);
      });
    onSettings((next) => {
      if (!disposed) setSettings(next);
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const save = useCallback(async (patch: Partial<Settings>) => {
    const next = { ...settings, ...patch };
    setSettings(next);
    try {
      const saved = await api.saveSettings(next);
      setSettings(saved);
      setError(null);
      return saved;
    } catch (e) {
      setError(String(e));
      throw e;
    }
  }, [settings]);

  return { settings, ready, error, save, setSettings };
}
