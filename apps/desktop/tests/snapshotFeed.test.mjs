import assert from "node:assert/strict";
import test from "node:test";
import { connectSnapshots } from "../src/lib/snapshotFeed.ts";

const turn = () => new Promise((done) => setImmediate(done));

function deferred() {
  let resolve;
  const promise = new Promise((done) => { resolve = done; });
  return { promise, resolve };
}

test("subscribes before fetching and rejects a delayed read and an older push", async () => {
  const subscribed = deferred();
  const initial = deferred();
  const seen = [];
  let push;
  let reads = 0;
  const feed = connectSnapshots({
    listen(handler) {
      push = handler;
      return subscribed.promise;
    },
    read() {
      reads++;
      return initial.promise;
    },
    onSnapshot: (value) => seen.push(value),
    onError: assert.fail,
  });
  assert.equal(reads, 0);
  subscribed.resolve(() => {});
  await turn();
  assert.equal(reads, 1);

  // Reset lowers the core revision. Capture order still identifies the newest view.
  const reset = { captureSequence: 3, revision: 0, sessions: [], pet: { mood: "idle" } };
  push(reset);
  initial.resolve({ captureSequence: 1, revision: 10, sessions: ["old question"] });
  await turn();
  push({ captureSequence: 2, revision: 11, pet: { mood: "waiting" } });
  assert.deepEqual(seen, [reset]);

  // A changed timer-derived mood can have the same core revision.
  const celebrating = { captureSequence: 4, revision: 1, pet: { mood: "celebrating" } };
  const idle = { captureSequence: 5, revision: 1, pet: { mood: "idle" } };
  push(celebrating);
  push(idle);
  push(celebrating);
  assert.deepEqual(seen, [reset, celebrating, idle]);
  feed.dispose();
});

test("fetch and poll still work when the push subscription fails", async () => {
  const seen = [];
  const errors = [];
  let reads = 0;
  const feed = connectSnapshots({
    listen: async () => { throw new Error("push unavailable"); },
    read: async () => {
      if (reads++ === 0) throw new Error("read unavailable");
      return { captureSequence: 1 };
    },
    onSnapshot: (value) => seen.push(value.captureSequence),
    onError: (error) => errors.push(String(error)),
  });
  await turn();
  assert.deepEqual(errors, ["Error: read unavailable"]);
  await feed.refresh();
  assert.deepEqual(seen, [1]);
  feed.dispose();
});

test("disposing during subscription removes the late listener without fetching", async () => {
  const subscribed = deferred();
  let removed = 0;
  let push;
  const feed = connectSnapshots({
    listen(handler) {
      push = handler;
      return subscribed.promise;
    },
    read: assert.fail,
    onSnapshot: assert.fail,
    onError: assert.fail,
  });
  feed.dispose();
  subscribed.resolve(() => { removed++; });
  push({ captureSequence: 1 });
  await turn();
  assert.equal(removed, 1);
});
