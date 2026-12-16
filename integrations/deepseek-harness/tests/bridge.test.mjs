import test from "node:test";
import assert from "node:assert/strict";
import {
  EventQueue,
  buildPermissionBody,
  buildQuestionBody,
  linkSignals,
  mapPermissionDecision,
  mapQuestionAnswers,
  mapSessionEvent,
  runtimePath,
} from "../bridge.js";

const session = { id: "sess-1", seq: 7, header: { cwd: "/tmp/project" } };

test("runtime path follows ISLET_PET_HOME and otherwise uses the app data directory", () => {
  assert.equal(
    runtimePath({ ISLET_PET_HOME: "/tmp/islet-home" }),
    "/tmp/islet-home/runtime/ingress.json",
  );
  assert.match(runtimePath({}), /\.islet-pet[/\\]runtime[/\\]ingress\.json$/);
});

test("linkSignals forwards abort once and removes listeners", () => {
  const first = new AbortController();
  const second = new AbortController();
  const linked = linkSignals([first.signal, second.signal]);
  first.abort();
  assert.equal(linked.signal.aborted, true);
  linked.dispose();
  assert.equal(second.signal.aborted, false);
});

test("question bodies preserve host ids, labels, and exact text while bounding metadata", () => {
  const questions = [
    {
      id: "q one",
      header: "  选择  ",
      question: "  使用哪一个？  ",
      detail: "  详情内容  ",
      options: [
        { label: "npm", description: "  使用 npm  " },
        { label: "pnpm" },
      ],
      multiSelect: false,
    },
    {
      id: "q2",
      question: "补充说明",
      options: [{ label: "甲" }],
      multiSelect: true,
    },
  ];
  const body = buildQuestionBody(questions);
  assert.equal(body.kind, "question");
  assert.deepEqual(body.questions, [
    {
      id: "q one",
      header: "选择",
      question: "  使用哪一个？  ",
      detail: "详情内容",
      options: [{ label: "npm", description: "使用 npm" }, { label: "pnpm" }],
      multiSelect: false,
      allowOther: true,
    },
    {
      id: "q2",
      question: "补充说明",
      options: [{ label: "甲" }],
      multiSelect: true,
      allowOther: true,
    },
  ]);
});

test("unsupported, ambiguous, or oversized host questions fall back untouched", () => {
  const base = { id: "q", question: "问？", options: [] };
  assert.equal(buildQuestionBody([{ ...base, intent: { kind: "plan-review" } }]), null);
  assert.equal(buildQuestionBody([base, base]), null);
  assert.equal(buildQuestionBody([{ ...base, id: " " }]), null);
  assert.equal(buildQuestionBody([{ ...base, id: "x".repeat(129) }]), null);
  assert.equal(buildQuestionBody([{ ...base, question: " " }]), null);
  assert.equal(buildQuestionBody([{ ...base, question: "x".repeat(2_001) }]), null);
  assert.equal(buildQuestionBody([{ ...base, options: [{ label: "a" }, { label: "a" }] }]), null);
  assert.equal(buildQuestionBody([{ ...base, options: [{ label: " " }] }]), null);
  assert.equal(
    buildQuestionBody([{ ...base, options: Array.from({ length: 17 }, (_, i) => ({ label: `o${i}` })) }]),
    null,
  );
  assert.equal(buildQuestionBody(Array.from({ length: 17 }, (_, i) => ({ ...base, id: `q${i}` }))), null);
});

test("answers map exactly, including explicit skips and free text", () => {
  const body = buildQuestionBody([
    { id: "single", question: "单选", options: [{ label: "甲" }, { label: "乙" }] },
    { id: "multi", question: "多选", options: [{ label: "一" }, { label: "二" }], multiSelect: true },
    { id: "free", question: "自由作答", options: [] },
  ]);
  const mapped = mapQuestionAnswers(body.questions, {
    answers: [
      { id: "single", selected: [], custom: "  自定义  " },
      { id: "multi", selected: ["一", "二"], custom: "补充" },
      { id: "free", selected: [] },
    ],
  });
  assert.deepEqual(mapped, {
    answers: [
      { id: "single", selected: [], custom: "自定义" },
      { id: "multi", selected: ["一", "二"], custom: "补充" },
      { id: "free", selected: [] },
    ],
  });
});

test("answers with missing ids, invented labels, or mixed single-select data are rejected", () => {
  const body = buildQuestionBody([
    { id: "q1", question: "单选", options: [{ label: "甲" }, { label: "乙" }] },
    { id: "q2", question: "多选", options: [{ label: "A" }, { label: "B" }], multiSelect: true },
  ]);
  const valid = {
    answers: [
      { id: "q1", selected: ["甲"] },
      { id: "q2", selected: ["A"] },
    ],
  };
  assert.notEqual(mapQuestionAnswers(body.questions, valid), null);
  assert.equal(mapQuestionAnswers(body.questions, { answers: [valid.answers[0]] }), null);
  assert.equal(mapQuestionAnswers(body.questions, { answers: [...valid.answers, { id: "q1", selected: [] }] }), null);
  assert.equal(
    mapQuestionAnswers(body.questions, {
      answers: [
        { id: "q1", selected: ["编造"] },
        { id: "q2", selected: ["A"] },
      ],
    }),
    null,
  );
  assert.equal(
    mapQuestionAnswers(body.questions, {
      answers: [
        { id: "q1", selected: [] , custom: "自己写" },
        { id: "q2", selected: ["A"] },
      ],
    }).answers[0].custom,
    "自己写",
  );
  assert.equal(
    mapQuestionAnswers(body.questions, {
      answers: [
        { id: "q1", selected: ["甲"], custom: "不能并存" },
        { id: "q2", selected: ["A"] },
      ],
    }),
    null,
  );
  assert.equal(
    mapQuestionAnswers(body.questions, {
      answers: [
        { id: "q1", selected: ["甲", "甲"] },
        { id: "q2", selected: ["A"] },
      ],
    }),
    null,
  );
  assert.equal(
    mapQuestionAnswers(body.questions, {
      answers: [
        { id: "q1", selected: ["甲"] },
        { id: "q2", selected: ["A"], custom: "x".repeat(4_001) },
      ],
    }),
    null,
  );
});

test("permission bodies use a localized display reason and carry no arguments", () => {
  const body = buildPermissionBody({
    toolName: " bash ",
    reason: "raw reason",
    displayReason: { en: "Run tests", zh: "  运行测试  " },
    arguments: { command: "secret" },
  });
  assert.deepEqual(body, {
    kind: "permission",
    permission: { toolName: "bash", reason: "运行测试" },
  });
  assert.deepEqual(
    buildPermissionBody({ toolName: "edit", displayReason: { en: "Edit file" } }),
    { kind: "permission", permission: { toolName: "edit", reason: "Edit file" } },
  );
  assert.deepEqual(
    buildPermissionBody({ toolName: "edit", reason: "bare" }),
    { kind: "permission", permission: { toolName: "edit", reason: "bare" } },
  );
  assert.equal(buildPermissionBody({ toolName: "x".repeat(161) }), null);
  assert.equal(buildPermissionBody({ toolName: "bad\u0000name" }), null);
});

test("only one-shot allow or reject decisions are accepted", () => {
  assert.equal(mapPermissionDecision({ decision: "allow-once" }), "allow-once");
  assert.equal(mapPermissionDecision({ answers: [], decision: "reject" }), "reject");
  assert.equal(mapPermissionDecision({ decision: "allow" }), null);
  assert.equal(mapPermissionDecision({ decision: "always" }), null);
  assert.equal(mapPermissionDecision({ answers: [{ id: "x", selected: [] }], decision: "allow-once" }), null);
});

test("human prompts and tool activity map to content-free status events", () => {
  const secret = "TOP-SECRET-PROMPT";
  const [prompt] = mapSessionEvent(session, {
    type: "user/message",
    seq: 8,
    time: 1_700_000_000_000,
    data: { role: "user", source: { kind: "user" }, content: [{ type: "text", text: secret }] },
  });
  assert.equal(prompt.kind, "prompt.submitted");
  assert.equal(prompt.id, "dsh:sess-1:8:prompt.submitted");
  assert.equal(prompt.host, "dsh");
  assert.equal(prompt.sessionId, "sess-1");
  assert.equal(prompt.ts, 1_700_000_000_000);
  assert.equal(JSON.stringify(prompt).includes(secret), false);

  assert.deepEqual(
    mapSessionEvent(session, {
      type: "user/message",
      seq: 9,
      data: { role: "user", source: { kind: "injected" }, content: secret },
    }),
    [],
  );

  const [call] = mapSessionEvent(session, {
    type: "tool/call",
    seq: 10,
    data: { callId: "c1", name: "bash", arguments: JSON.stringify({ command: secret }) },
  });
  assert.equal(call.kind, "activity.started");
  assert.equal(call.payload.label, "使用工具 bash");
  assert.equal(JSON.stringify(call).includes(secret), false);

  const [result] = mapSessionEvent(
    session,
    {
      type: "tool/result",
      seq: 11,
      data: { message: { toolCallId: "c1", isError: true, content: secret } },
    },
    { toolName: "bash" },
  );
  assert.equal(result.kind, "activity.finished");
  assert.equal(result.payload.label, "工具调用失败：bash");
  assert.equal(JSON.stringify(result).includes(secret), false);

  const [start] = mapSessionEvent(session, { type: "turn/start", seq: 12, data: { turn: 1 } });
  assert.equal(start.kind, "activity.started");
  assert.equal(start.payload.label, "开始处理");
});

test("turn endings never claim completion for failure, abort, interruption, or unknown reasons", () => {
  const end = (reason) =>
    mapSessionEvent(session, { type: "turn/end", seq: 20, data: { turn: 1, reason: { kind: reason } } });
  assert.equal(end("completed")[0].kind, "turn.completed");
  for (const reason of ["error", "blocked", "max-tokens"]) {
    const [event] = end(reason);
    assert.equal(event.kind, "turn.failed");
    assert.equal(JSON.stringify(event).includes("raw-error"), false);
    assert.ok(event.payload.message);
  }
  for (const reason of ["aborted", "interrupted", "some-future-reason"]) {
    assert.equal(end(reason)[0].kind, "turn.cancelled");
  }
  assert.deepEqual(end("forked"), []);
  assert.deepEqual(
    mapSessionEvent(session, { type: "user/message", seq: 99, data: {} }),
    [],
  );
});

test("event queue is bounded, drops oldest status events, and survives sender failures", async () => {
  let release;
  const sent = [];
  const queue = new EventQueue({
    maxSize: 3,
    sender: async (event) => {
      sent.push(event);
      if (event === 1) await new Promise((resolve) => { release = resolve; });
      if (event === 3) throw new Error("sender failed");
    },
  });
  queue.push(1);
  for (let i = 2; i <= 5; i += 1) queue.push(i);
  assert.deepEqual(sent, [1]);
  release();
  await new Promise((resolve) => setTimeout(resolve, 20));
  assert.deepEqual(sent, [1, 3, 4, 5]);
  queue.dispose();
  queue.push(6);
  await new Promise((resolve) => setTimeout(resolve, 5));
  assert.deepEqual(sent, [1, 3, 4, 5]);
});
