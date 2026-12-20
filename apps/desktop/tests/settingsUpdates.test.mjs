import assert from "node:assert/strict";
import test from "node:test";
import { createSettingsUpdates } from "../src/lib/settingsUpdates.ts";

function deferred() {
  let resolve, reject;
  const promise = new Promise((ok, fail) => { resolve = ok; reject = fail; });
  return { promise, resolve, reject };
}

test("queues rapid preference edits without losing a newer drag update", async () => {
  const first = deferred();
  const second = deferred();
  const writes = [];
  let visible;
  const initial = { petScale: 1, petEnabled: true, petX: null, petY: null };
  const updates = createSettingsUpdates(initial, (patch) => {
    writes.push(patch);
    return writes.length === 1 ? first.promise : second.promise;
  }, (next) => { visible = next; });

  const one = updates.save({ petScale: 1.2 });
  const two = updates.save({ petScale: 1.3 });
  await Promise.resolve();
  assert.deepEqual(writes, [{ petScale: 1.2 }]);
  assert.equal(visible.petScale, 1.3);

  const dragged = { ...initial, petScale: 1.2, petX: -40, petY: 90, revision: 3 };
  updates.receive(dragged);
  first.resolve({ ...initial, petScale: 1.2, revision: 2 });
  await one;
  assert.equal(visible.petScale, 1.3);
  assert.equal(visible.petX, -40);

  second.resolve({ ...dragged, petScale: 1.3, revision: 4 });
  await two;
  updates.receive({ ...initial, revision: 1 });
  assert.deepEqual(writes, [{ petScale: 1.2 }, { petScale: 1.3 }]);
  assert.deepEqual(visible, { petScale: 1.3, petEnabled: true, petX: -40, petY: 90 });
});

test("a failed write rolls back just its optimistic patch and does not stop later saves", async () => {
  const first = deferred();
  const second = deferred();
  const initial = { petScale: 1, petEnabled: true };
  let visible;
  const responses = [first.promise, second.promise];
  const updates = createSettingsUpdates(initial, () => responses.shift(), (next) => { visible = next; });
  const failed = updates.save({ petEnabled: false });
  const saved = updates.save({ petScale: 1.4 });
  assert.deepEqual(visible, { petEnabled: false, petScale: 1.4 });
  first.reject(new Error("disk error"));
  await assert.rejects(failed, /disk error/);
  assert.deepEqual(visible, { petEnabled: true, petScale: 1.4 });
  second.resolve({ ...initial, petScale: 1.4, revision: 2 });
  await saved;
  assert.deepEqual(visible, { petEnabled: true, petScale: 1.4 });
});

test("dismissal updates propagate without changing per-screen expansion or Dock preferences", async () => {
  const initial = {
    islandDismissMode: "outsideClick",
    islandDisplays: { display: { expandMode: "click" } },
    dockVisible: false,
    menuBarIcon: true,
  };
  let visible;
  const updates = createSettingsUpdates(initial, async (patch) => ({
    ...initial, ...patch, revision: 2,
  }), (next) => { visible = next; });
  await updates.save({ islandDismissMode: "button" });
  assert.deepEqual(visible, { ...initial, islandDismissMode: "button" });
  updates.receive({ ...initial, revision: 1 });
  assert.equal(visible.islandDismissMode, "button");
});
