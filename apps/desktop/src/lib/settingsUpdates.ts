import type { Settings, SettingsPatch, SettingsView } from "./types";

export function createSettingsUpdates(
  initial: Settings,
  write: (patch: SettingsPatch) => Promise<SettingsView>,
  onChange: (settings: Settings) => void,
) {
  let committed = initial;
  let revision = 0;
  let tail = Promise.resolve();
  const pending = new Set<{ patch: SettingsPatch }>();

  function notify() {
    onChange(Object.assign({}, committed, ...Array.from(pending, (item) => item.patch)));
  }

  function receive(next: SettingsView) {
    if (next.revision <= revision) return;
    const { revision: savedRevision, ...settings } = next;
    revision = savedRevision;
    committed = settings;
    notify();
  }

  function save(patch: SettingsPatch) {
    const item = { patch };
    pending.add(item);
    notify();
    // Keep same-field changes (such as a slider) in input order.
    const result = tail.then(async () => {
      try {
        receive(await write(patch));
      } finally {
        pending.delete(item);
        notify();
      }
    });
    tail = result.catch(() => undefined);
    return result;
  }

  return { receive, save };
}
