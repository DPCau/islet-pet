import assert from "node:assert/strict";
import test from "node:test";
import { firmwareDetails, FIRMWARE_ACTION_LABEL } from "../src/lib/deviceFirmware.ts";

const status = {
  board: "waveshare-p4-4.3",
  layout: "landscape",
  currentVersion: "0.2.1",
  targetVersion: "0.3.0",
  phase: "paused",
  progress: 33,
  reason: null,
  actions: ["resume", "cancel"],
};

test("shows the firmware versions and preserves the simulated progress while paused", () => {
  const view = firmwareDetails(status);
  assert.equal(view.title, "传输已暂停 · 33%");
  assert.equal(view.version, "waveshare-p4-4.3 · 横屏 · 当前 0.2.1 → 目标 0.3.0");
  assert.deepEqual(status.actions.map((action) => FIRMWARE_ACTION_LABEL[action]), ["继续传输", "取消模拟"]);
});

test("renders verification and activation as separate phases after data transfer", () => {
  const title = (phase) => firmwareDetails({ ...status, phase, progress: 100 }).title;
  assert.equal(title("verifying"), "正在校验");
  assert.equal(title("ready"), "等待确认激活");
  assert.equal(title("activating"), "正在激活");
  assert.equal(title("completed"), "模拟更新完成");
});
