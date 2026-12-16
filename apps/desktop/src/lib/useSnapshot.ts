import { useCallback, useEffect, useState } from "react";
import { api, onSnapshot } from "./api";
import type { AppSnapshot } from "./types";

const EMPTY: AppSnapshot = {
  revision: 0,
  sessions: [],
  recent: [],
  pet: { mood: "idle", animation: "idle" },
  unread: 0,
  generatedAt: Date.now(),
};

export function useSnapshot() {
  const [snapshot, setSnapshot] = useState<AppSnapshot>(EMPTY);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const next = await api.snapshot();
      setSnapshot(next);
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setReady(true);
    }
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void refresh();
    onSnapshot((next) => {
      if (!disposed) setSnapshot(next);
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch((e) => setError(String(e)));
    const poll = window.setInterval(() => {
      if (document.visibilityState === "visible") void refresh();
    }, 8000);
    return () => {
      disposed = true;
      unlisten?.();
      window.clearInterval(poll);
    };
  }, [refresh]);

  return { snapshot, ready, error, refresh };
}
