import test from "node:test";
import assert from "node:assert/strict";
import { readFile, stat } from "node:fs/promises";
import { apply, name } from "../index.js";

test("package manifest, patch, locales, and icon are a self-contained Host-only bundle", async () => {
  const manifestUrl = new URL("../package.json", import.meta.url);
  const manifest = JSON.parse(await readFile(manifestUrl, "utf8"));
  assert.equal(manifest.name, "dsh-islet-pet-bridge");
  assert.equal(manifest.type, "module");
  assert.equal(manifest.exports["."], "./index.js");
  assert.equal(manifest.exports["./icon"], "./icon.svg");
  assert.equal(manifest.icon, "./icon.svg");
  assert.equal(manifest.dsh.bundle.patch, "./cordis.patch.yml");
  assert.equal(manifest.engines.dsh, "^0.3.0-rc.3");
  assert.equal(manifest.dependencies, undefined);
  assert.ok(manifest.files.includes("icon.svg"));
  assert.ok(manifest.files.includes("bridge.js"));
  assert.ok(manifest.files.includes("README.md"));
  for (const file of manifest.files) {
    if (file.includes("*")) continue;
    const info = await stat(new URL(`../${file}`, import.meta.url));
    assert.equal(info.isFile(), true, `${file} should be a file`);
  }
  const patch = await readFile(new URL("../cordis.patch.yml", import.meta.url), "utf8");
  assert.match(patch, /id:\s*islet-pet-bridge/);
  assert.match(patch, /name:\s*dsh-islet-pet-bridge/);
  for (const locale of ["en", "zh"]) {
    const text = await readFile(new URL(`../locale/${locale}.json`, import.meta.url), "utf8");
    const value = JSON.parse(text);
    assert.ok(value.meta.title);
    assert.ok(value.meta.description);
    if (locale === "zh") assert.ok(value.meta.description.includes("DeepSeek Harness"));
  }
  const icon = await readFile(new URL("../icon.svg", import.meta.url), "utf8");
  assert.match(icon, /<svg[^>]+xmlns="http:\/\/www\.w3\.org\/2000\/svg"/);
});

test("apply registers scoped approvals, questions, and observation with prepend order", async () => {
  const listeners = new Map();
  const cleanups = [];
  let disposerCalls = 0;
  const ctx = {
    on(event, listener, options) {
      listeners.set(event, { listener, options });
      return () => {
        listeners.delete(event);
        disposerCalls += 1;
      };
    },
    effect(execute) {
      const cleanup = execute();
      assert.equal(typeof cleanup, "function");
      cleanups.push(cleanup);
      return () => {};
    },
  };
  assert.equal(name, "islet-pet-bridge");
  apply(ctx);
  assert.deepEqual(
    new Set(listeners.keys()),
    new Set([
      "session/event",
      "agent/created",
      "agent/disposed",
      "approval/request",
      "user-questions/request",
    ]),
  );
  assert.equal(listeners.get("approval/request").options.prepend, true);
  assert.equal(listeners.get("user-questions/request").options.prepend, true);

  assert.doesNotThrow(() => listeners.get("session/event").listener(null, null));
  assert.doesNotThrow(() => listeners.get("agent/created").listener({}));
  assert.doesNotThrow(() => listeners.get("agent/disposed").listener({}));

  let nextCalls = 0;
  const next = async () => {
    nextCalls += 1;
    return "host-answer";
  };
  assert.equal(
    await listeners.get("approval/request").listener({}, next),
    "host-answer",
  );
  assert.equal(
    await listeners.get("user-questions/request").listener(
      { agent: { id: "s" }, questions: [{ id: "q", question: "?" }], wait: { callId: "c" } },
      next,
    ),
    "host-answer",
  );
  assert.equal(nextCalls, 2);

  assert.equal(cleanups.length, 1);
  cleanups[0]();
  assert.equal(listeners.size, 0);
  assert.equal(disposerCalls, 5);
});
