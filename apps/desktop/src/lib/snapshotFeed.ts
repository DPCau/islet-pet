import type { WindowSnapshot } from "./types";

type SnapshotFeed = {
  listen: (handler: (snapshot: WindowSnapshot) => void) => Promise<() => void>;
  read: () => Promise<WindowSnapshot>;
  onSnapshot: (snapshot: WindowSnapshot) => void;
  onError: (error: unknown) => void;
};

export function connectSnapshots({ listen, read, onSnapshot, onError }: SnapshotFeed) {
  let disposed = false;
  let unlisten: (() => void) | undefined;
  let accepted = 0;

  function receive(snapshot: WindowSnapshot) {
    if (disposed || snapshot.captureSequence <= accepted) return;
    accepted = snapshot.captureSequence;
    onSnapshot(snapshot);
  }

  async function refresh() {
    if (disposed) return;
    try {
      receive(await read());
    } catch (error) {
      // Do not replace a usable pushed view with a poll/IPC failure.
      if (!disposed && accepted === 0) onError(error);
    }
  }

  void (async () => {
    try {
      unlisten = await listen(receive);
    } catch {
      // Reading remains available if listening fails.
    }
    if (disposed) unlisten?.();
    else await refresh();
  })();

  return {
    refresh,
    dispose() {
      if (disposed) return;
      disposed = true;
      unlisten?.();
    },
  };
}
