import assert from "node:assert/strict";
import test from "node:test";
import { DEFAULT_ISLAND_TIMING, displaySliderPatch, displayWidth, resetDisplayGeometry } from "../src/lib/islandDisplay.ts";

test("a calibrated external width stays fixed until the user enables adaptive sizing", () => {
  assert.deepEqual(displayWidth({}), { adaptive: true, min: 144, max: 280 });
  assert.equal(displayWidth({ width: null, adaptiveWidth: null }).adaptive, true);
  assert.equal(displayWidth({ width: 182 }).adaptive, false);
  assert.equal(displayWidth({ adaptiveWidth: false }).adaptive, false);
  assert.deepEqual(displayWidth({ width: 182, adaptiveWidth: true, minWidth: 100, maxWidth: 300 }),
    { adaptive: true, min: 100, max: 300 });
});

test("width sliders can use the full scale without inverting their saved range", () => {
  assert.deepEqual(displaySliderPatch({}, "minWidth", 320), { minWidth: 320, maxWidth: 320 });
  assert.deepEqual(displaySliderPatch({}, "maxWidth", 120), { minWidth: 120, maxWidth: 120 });
  assert.deepEqual(displaySliderPatch({ minWidth: 120 }, "maxWidth", 130), { maxWidth: 130 });
  assert.deepEqual(displaySliderPatch({ maxWidth: 380 }, "minWidth", 340), { minWidth: 340 });
  assert.deepEqual(displaySliderPatch({}, "menuMoveMs", 0), { menuMoveMs: 0 });
});

test("resetting geometry leaves expansion, visibility and all four timing choices intact", () => {
  const saved = {
    visible: false, expandMode: "click",
    menuEnterDelayMs: 0, menuExitDelayMs: 600, menuMoveMs: 520, shrinkDelayMs: 1000,
  };
  const reset = resetDisplayGeometry({
    ...saved, width: 182, minWidth: 118, maxWidth: 380, adaptiveWidth: false, menuGap: 11, radius: 9,
  });
  assert.deepEqual(reset, saved);
  assert.deepEqual(displayWidth(reset), displayWidth({}));
  assert.deepEqual(DEFAULT_ISLAND_TIMING, {
    menuEnterDelayMs: 0, menuExitDelayMs: 200, menuMoveMs: 240, shrinkDelayMs: 400,
  });
});
