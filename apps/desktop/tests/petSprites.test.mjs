import assert from "node:assert/strict";
import { test } from "node:test";
import { spriteCell } from "../src/lib/petSprites.ts";

// Wire keys are sorted by Rust's BTreeMap, not by their order in the spritesheet.
const sheet = {
  animations: {
    failed: { row: 5, frames: 8 },
    idle: { row: 0, frames: 6 },
    jumping: { row: 4, frames: 5 },
    running: { row: 7, frames: 6 },
    waiting: { row: 6, frames: 6 },
  },
};

test("uses the declared grid row regardless of object key order", () => {
  for (const [mood, row] of [["idle", 0], ["working", 7], ["waiting", 6], ["celebrating", 4], ["failed", 5]]) {
    assert.deepEqual(spriteCell(sheet, mood, 0, false), { row, column: 0 });
  }
});

test("loops only the usable frames for looping moods", () => {
  assert.deepEqual(spriteCell(sheet, "waiting", 749, false), { row: 6, column: 5 });
  assert.deepEqual(spriteCell(sheet, "waiting", 750, false), { row: 6, column: 0 });
  assert.deepEqual(spriteCell(sheet, "working", 600, false), { row: 7, column: 0 });
});

test("returns to idle after celebrating and holds the last failure frame", () => {
  assert.deepEqual(spriteCell(sheet, "celebrating", 624, false), { row: 4, column: 4 });
  assert.deepEqual(spriteCell(sheet, "celebrating", 625, false), { row: 0, column: 0 });
  assert.deepEqual(spriteCell(sheet, "failed", 4000, false), { row: 5, column: 7 });
});

test("reduced motion stays on the first frame of the selected mood", () => {
  assert.deepEqual(spriteCell(sheet, "celebrating", 4000, true), { row: 4, column: 0 });
});
