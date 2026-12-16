import test from "node:test";
import assert from "node:assert/strict";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Bridge } from "../bridge.js";
import { MockIsletPet } from "./mock-app.mjs";

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function waitFor(predicate, timeout = 2_000) {
  const deadline = Date.now() + timeout;
  for (;;) {
    const value = predicate();
    if (value) return value;
    if (Date.now() > deadline) throw new Error("timed out waiting for bridge test condition");
    await sleep(5);
  }
}

async function setup(options = {}) {
  const mock = await new MockIsletPet().start();
  const bridge = new Bridge({
    env: { ISLET_PET_HOME: mock.home },
    waitMs: 5,
    submitTimeoutMs: 120,
    lookupTimeoutMs: 120,
    cancelTimeoutMs: 120,
    ackTimeoutMs: 120,
    eventTimeoutMs: 120,
    ...options,
  });
  return {
    mock,
    bridge,
    async close() {
      bridge.dispose();
      await mock.stop();
    },
  };
}

const approval = (extra = {}) => ({
  agent: { id: "session-1" },
  toolName: "bash",
  reason: "run the tests",
  ...extra,
});

test("approval: allow once is acknowledged and the question is never delegated", async () => {
  const { mock, bridge, close } = await setup();
  try {
    let nextCalls = 0;
    const pending = bridge.handleApproval(approval(), async () => {
      nextCalls += 1;
      return "unavailable";
    });
    const interaction = await waitFor(() => mock.interactionList()[0]);
    assert.equal(interaction.kind, "permission");
    assert.deepEqual(interaction.permission, { toolName: "bash", reason: "run the tests" });
    assert.equal(interaction.sessionId, "session-1");
    assert.equal(interaction.host, "dsh");
    mock.answer(interaction.id, { answers: [], decision: "allow-once" });
    assert.equal(await pending, "allowed-once");
    await waitFor(() => mock.interactions.get(interaction.id)?.state === "confirmed");
    assert.equal(nextCalls, 0);
  } finally {
    await close();
  }
});

test("approval: reject is the only other accepted decision", async () => {
  const { mock, bridge, close } = await setup();
  try {
    const pending = bridge.handleApproval(approval(), async () => "fallback");
    const interaction = await waitFor(() => mock.interactionList()[0]);
    mock.answer(interaction.id, { answers: [], decision: "reject" });
    assert.equal(await pending, "rejected");
    await waitFor(() => mock.interactions.get(interaction.id)?.state === "confirmed");
  } finally {
    await close();
  }
});

test("approval: no runtime file delegates to the host without writing anything", async () => {
  const home = await mkdtemp(join(tmpdir(), "islet-pet-bridge-missing-"));
  const bridge = new Bridge({
    env: { ISLET_PET_HOME: join(home, "not-running") },
    waitMs: 5,
  });
  try {
    let nextCalls = 0;
    const result = await bridge.handleApproval(approval(), async () => {
      nextCalls += 1;
      return "host-answer";
    });
    assert.equal(result, "host-answer");
    assert.equal(nextCalls, 1);
  } finally {
    bridge.dispose();
    await rm(home, { recursive: true, force: true });
  }
});

test("approval: an authentication rejection delegates instead of retrying forever", async () => {
  const { mock, bridge, close } = await setup();
  try {
    mock.token = "different-token";
    let nextCalls = 0;
    const result = await bridge.handleApproval(approval(), async () => {
      nextCalls += 1;
      return "fallback";
    });
    assert.equal(result, "fallback");
    assert.equal(nextCalls, 1);
    assert.equal(mock.interactions.size, 0);
  } finally {
    await close();
  }
});

test("question: maps exact ids, selections, custom text, and skipped answers back to the host", async () => {
  const { mock, bridge, close } = await setup();
  try {
    const questions = [
      {
        id: "package",
        header: "包管理器",
        question: "选哪一个？",
        detail: "只影响本次测试",
        options: [{ label: "npm" }, { label: "pnpm" }],
      },
      {
        id: "extras",
        question: "还要做什么？",
        options: [{ label: "lint" }, { label: "测试" }],
        multiSelect: true,
      },
      { id: "note", question: "补充说明", options: [] },
    ];
    let nextCalls = 0;
    const pending = bridge.handleUserQuestions(
      { agent: { id: "session-2" }, questions },
      async () => {
        nextCalls += 1;
        return { answers: [] };
      },
    );
    const interaction = await waitFor(() => mock.interactionList()[0]);
    assert.equal(interaction.kind, "question");
    assert.equal(interaction.questions.length, 3);
    assert.equal(interaction.questions[0].id, "package");
    assert.equal(interaction.questions[0].question, "选哪一个？");
    assert.equal(interaction.questions[1].multiSelect, true);
    assert.ok(interaction.questions.every((question) => question.allowOther === true));

    mock.answer(interaction.id, {
      answers: [
        { id: "package", selected: [], custom: "  使用 yarn  " },
        { id: "extras", selected: ["lint", "测试"], custom: "顺便格式化" },
        { id: "note", selected: [] },
      ],
    });
    const result = await pending;
    assert.deepEqual(result, {
      answers: [
        { id: "package", selected: [], custom: "使用 yarn" },
        { id: "extras", selected: ["lint", "测试"], custom: "顺便格式化" },
        { id: "note", selected: [] },
      ],
    });
    await waitFor(() => mock.interactions.get(interaction.id)?.state === "confirmed");
    assert.equal(nextCalls, 0);
  } finally {
    await close();
  }
});

test("question: timed, wait-backed, and intent-bearing requests always stay with the host", async () => {
  const { mock, bridge, close } = await setup();
  try {
    let nextCalls = 0;
    const next = async () => {
      nextCalls += 1;
      return { answers: [] };
    };
    const base = {
      agent: { id: "session-3" },
      questions: [{ id: "q", question: "继续吗？", options: [{ label: "是" }, { label: "否" }] }],
    };
    await bridge.handleUserQuestions({ ...base, wait: { callId: "c1", timed: true } }, next);
    await bridge.handleUserQuestions({ ...base, timeout: { id: "timeout-1" } }, next);
    await bridge.handleUserQuestions({ ...base, timeoutMs: 30000 }, next);
    await bridge.handleUserQuestions(
      {
        ...base,
        questions: [{ ...base.questions[0], intent: { kind: "plan-review", approve: "是" } }],
      },
      next,
    );
    assert.equal(nextCalls, 4);
    assert.equal(mock.interactions.size, 0);
  } finally {
    await close();
  }
});

test("question: an invalid answer is acknowledged as failed and never returned", async () => {
  const { mock, bridge, close } = await setup();
  try {
    let nextCalls = 0;
    const pending = bridge.handleUserQuestions(
      {
        agent: { id: "session-4" },
        questions: [{ id: "q", question: "选？", options: [{ label: "甲" }] }],
      },
      async () => {
        nextCalls += 1;
        return { answers: [] };
      },
    );
    const interaction = await waitFor(() => mock.interactionList()[0]);
    mock.answer(interaction.id, { answers: [{ id: "q", selected: ["编造答案"] }] });
    await assert.rejects(pending, /不匹配/);
    await waitFor(() => mock.interactions.get(interaction.id)?.state === "failed");
    assert.equal(nextCalls, 0);
  } finally {
    await close();
  }
});

test("wait: pending timeouts are not skipped answers; the request stays pending until answered", async () => {
  const { mock, bridge, close } = await setup({ waitMs: 15 });
  try {
    let settled = false;
    const pending = bridge.handleUserQuestions(
      {
        agent: { id: "session-5" },
        questions: [{ id: "q", question: "等多久？", options: [{ label: "继续" }] }],
      },
      async () => ({ answers: [{ id: "q", selected: [] }] }),
    );
    pending.then(
      () => {
        settled = true;
      },
      () => {
        settled = true;
      },
    );
    const interaction = await waitFor(() => mock.interactionList()[0]);
    await sleep(70);
    assert.equal(settled, false);
    assert.equal(mock.interactions.get(interaction.id).state, "pending");
    assert.equal(mock.interactions.get(interaction.id).answer, null);
    mock.answer(interaction.id, { answers: [{ id: "q", selected: ["继续"] }] });
    assert.deepEqual(await pending, { answers: [{ id: "q", selected: ["继续"] }] });
  } finally {
    await close();
  }
});

test("abort: approval is cancelled before returning and never allows the tool", async () => {
  const { mock, bridge, close } = await setup();
  try {
    const controller = new AbortController();
    let nextCalls = 0;
    const pending = bridge.handleApproval(approval({ signal: controller.signal }), async () => {
      nextCalls += 1;
      return "fallback";
    });
    const interaction = await waitFor(() => mock.interactionList()[0]);
    controller.abort();
    assert.equal(await pending, "cancelled");
    await waitFor(() => mock.interactions.get(interaction.id)?.state === "cancelled");
    assert.equal(nextCalls, 0);
  } finally {
    await close();
  }
});

test("abort: a question rejects and discards an answer already pending in the app", async () => {
  const { mock, bridge, close } = await setup();
  try {
    const controller = new AbortController();
    const pending = bridge.handleUserQuestions(
      {
        agent: { id: "session-6" },
        questions: [{ id: "q", question: "选？", options: [{ label: "甲" }] }],
        signal: controller.signal,
      },
      async () => ({ answers: [{ id: "q", selected: ["甲"] }] }),
    );
    const interaction = await waitFor(() => mock.interactionList()[0]);
    mock.mode.holdWaitResponse = true;
    mock.answer(interaction.id, { answers: [{ id: "q", selected: ["甲"] }] });
    controller.abort();
    mock.mode.holdWaitResponse = false;
    await assert.rejects(pending, /取消/);
    await waitFor(() => mock.interactions.get(interaction.id)?.state === "cancelled");
    assert.equal(mock.interactions.get(interaction.id).answer, null);
  } finally {
    await close();
  }
});

test("dispose: unloading the plugin cancels an in-flight request and resolves fail-closed", async () => {
  const { mock, bridge, close } = await setup();
  try {
    let nextCalls = 0;
    const pending = bridge.handleApproval(approval(), async () => {
      nextCalls += 1;
      return "fallback";
    });
    const interaction = await waitFor(() => mock.interactionList()[0]);
    bridge.dispose();
    assert.equal(await pending, "cancelled");
    await waitFor(() => mock.interactions.get(interaction.id)?.state === "cancelled");
    assert.equal(nextCalls, 0);
  } finally {
    await close();
  }
});

test("ack: a lost acknowledgement does not change the user's answer or reopen the question", async () => {
  const { mock, bridge, close } = await setup();
  try {
    mock.mode.failAck = true;
    const pending = bridge.handleApproval(approval(), async () => "fallback");
    const interaction = await waitFor(() => mock.interactionList()[0]);
    mock.answer(interaction.id, { answers: [], decision: "allow-once" });
    assert.equal(await pending, "allowed-once");
    assert.equal(mock.interactions.get(interaction.id).state, "answered");
  } finally {
    await close();
  }
});

test("POST loss: a lookup confirms the generated id before the bridge starts waiting", async () => {
  const { mock, bridge, close } = await setup();
  try {
    mock.mode.dropCreateResponse = true;
    let nextCalls = 0;
    const pending = bridge.handleApproval(approval(), async () => {
      nextCalls += 1;
      return "fallback";
    });
    const interaction = await waitFor(() => mock.interactionList()[0]);
    assert.equal(interaction.state, "pending");
    mock.answer(interaction.id, { answers: [], decision: "allow-once" });
    assert.equal(await pending, "allowed-once");
    assert.equal(nextCalls, 0);
  } finally {
    await close();
  }
});

test("lost wait: an accepted request fails closed as unavailable and is never delegated", async () => {
  const { mock, bridge, close } = await setup();
  try {
    mock.mode.failWait = true;
    let nextCalls = 0;
    const pending = bridge.handleApproval(approval(), async () => {
      nextCalls += 1;
      return "fallback";
    });
    const interaction = await waitFor(() => mock.interactionList()[0]);
    assert.equal(await pending, "unavailable");
    await waitFor(() => mock.interactions.get(interaction.id)?.state === "cancelled");
    assert.equal(nextCalls, 0);
  } finally {
    await close();
  }
});

test("events: only content-free lifecycle/activity events are sent and state is stable", async () => {
  const { mock, bridge, close } = await setup();
  try {
    const secret = "SECRET-CONTENT-MUST-NOT-LEAVE-THE-HOST";
    const fakeSession = { id: "session-events", seq: 3, header: { cwd: "/tmp/project" } };
    bridge.onAgentCreated({ agent: { id: "session-events", session: fakeSession } });
    for (const event of [
      {
        type: "user/message",
        seq: 3,
        time: 1_700_000_000_000,
        data: { role: "user", source: { kind: "user" }, content: secret },
      },
      {
        type: "tool/call",
        seq: 4,
        time: 1_700_000_000_100,
        data: { callId: "call-1", name: "bash", arguments: JSON.stringify({ secret }) },
      },
      {
        type: "tool/result",
        seq: 5,
        time: 1_700_000_000_200,
        data: { message: { toolCallId: "call-1", content: secret } },
      },
      {
        type: "turn/end",
        seq: 6,
        time: 1_700_000_000_300,
        data: { turn: 1, reason: { kind: "aborted" } },
      },
    ]) {
      bridge.onSessionEvent(fakeSession, event);
    }
    bridge.onAgentDisposed({ agent: { id: "session-events", session: fakeSession } });
    await waitFor(() => mock.events.length >= 6);
    assert.deepEqual(
      mock.events.map((event) => event.kind),
      [
        "session.started",
        "prompt.submitted",
        "activity.started",
        "activity.finished",
        "turn.cancelled",
        "session.ended",
      ],
    );
    const serialized = JSON.stringify(mock.events);
    assert.equal(serialized.includes(secret), false);
    assert.equal(serialized.includes("call-1"), false);
    const ids = mock.events.map((event) => event.id);
    assert.equal(new Set(ids).size, ids.length);
    assert.ok(mock.events.every((event) => event.host === "dsh" && event.v === 1));
  } finally {
    await close();
  }
});
