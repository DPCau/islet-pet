import { useEffect, useState } from "react";
import { api, onSnapshot } from "./api";
import { connectSnapshots } from "./snapshotFeed";
import type { WindowSnapshot } from "./types";

const EMPTY: WindowSnapshot = {
  captureSequence: 0,
  revision: 0,
  sessions: [],
  interactions: [],
  recent: [],
  pet: { mood: "idle", animation: "idle" },
  unread: 0,
  generatedAt: Date.now(),
};

export function useSnapshot() {
  const [snapshot, setSnapshot] = useState<WindowSnapshot>(EMPTY);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const feed = connectSnapshots({
      listen: onSnapshot,
      read: api.snapshot,
      onSnapshot(next) {
        setSnapshot(next);
        setError(null);
        setReady(true);
      },
      onError(error) {
        setError(String(error));
        setReady(true);
      },
    });
    const poll = window.setInterval(() => {
      if (document.visibilityState === "visible") void feed.refresh();
    }, 8000);
    return () => {
      feed.dispose();
      window.clearInterval(poll);
    };
  }, []);

  return { snapshot, ready, error };
}
