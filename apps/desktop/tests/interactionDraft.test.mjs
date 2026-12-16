import assert from "node:assert/strict";
import test from "node:test";
import {
  buildInteractionAnswer,
  chooseInteractionOption,
  createInteractionDrafts,
  editInteractionCustom,
  interactionStatusCopy,
  isQuestionAnswered,
  latestResolvedInteraction,
  pendingInteractions,
  toggleInteractionSkip,
} from "../src/lib/interactionDraft.ts";

const single = {
  id: "platform",
  header: "平台",
  question: "要发布到哪个平台？",
  options: [
    { label: " macOS " },
    { label: "Linux" },
  ],
  multiSelect: false,
  allowOther: true,
};

const multi = {
  id: "features",
  question: "要包含哪些功能？",
  options: [{ label: "灵动岛" }, { label: "桌宠" }],
  multiSelect: true,
  allowOther: true,
};

function interaction(overrides = {}) {
  return {
    id: "interaction-1",
    host: "dsh",
    sessionId: "session-1",
    kind: "question",
    questions: [single, multi],
    state: "pending",
    createdAt: 100,
    expiresAt: 1000,
    ...overrides,
  };
}

test("a question stays unanswered until the user chooses, types, or skips it", () => {
  let drafts = createInteractionDrafts(interaction());
  assert.equal(isQuestionAnswered(drafts.platform), false);
  assert.equal(buildInteractionAnswer(interaction(), drafts), null);

  drafts = editInteractionCustom(drafts, single, "  Windows  ");
  assert.equal(isQuestionAnswered(drafts.platform), true);
  assert.deepEqual(drafts.platform.selected, []);

  drafts = chooseInteractionOption(drafts, single, " macOS ");
  assert.deepEqual(drafts.platform.selected, [" macOS "]);
  assert.equal(drafts.platform.custom, "");

  drafts = editInteractionCustom(drafts, single, "Windows");
  assert.deepEqual(drafts.platform.selected, []);
  drafts = editInteractionCustom(drafts, single, "   ");
  assert.equal(isQuestionAnswered(drafts.platform), false);

  drafts = toggleInteractionSkip(drafts, single);
  assert.equal(isQuestionAnswered(drafts.platform), true);
  drafts = chooseInteractionOption(drafts, single, "Linux");
  assert.equal(drafts.platform.skipped, false);
  assert.deepEqual(drafts.platform.selected, ["Linux"]);
});

test("multi-select keeps options and a custom supplement together", () => {
  let drafts = createInteractionDrafts(interaction());
  drafts = chooseInteractionOption(drafts, multi, "灵动岛");
  drafts = chooseInteractionOption(drafts, multi, "桌宠");
  drafts = editInteractionCustom(drafts, multi, "  其他  ");
  assert.deepEqual(drafts.features.selected, ["灵动岛", "桌宠"]);
  assert.equal(drafts.features.custom, "  其他  ");

  drafts = chooseInteractionOption(drafts, multi, "灵动岛");
  assert.deepEqual(drafts.features.selected, ["桌宠"]);

  drafts = toggleInteractionSkip(drafts, multi);
  assert.deepEqual(drafts.features.selected, []);
  assert.equal(drafts.features.custom, "");
  drafts = toggleInteractionSkip(drafts, multi);
  assert.equal(isQuestionAnswered(drafts.features), false);
});

test("batch answers preserve host ids and labels and represent skip explicitly", () => {
  let drafts = createInteractionDrafts(interaction());
  drafts = chooseInteractionOption(drafts, single, " macOS ");
  assert.equal(buildInteractionAnswer(interaction(), drafts), null);

  drafts = editInteractionCustom(drafts, multi, "  自定义补充  ");
  assert.deepEqual(buildInteractionAnswer(interaction(), drafts), {
    answers: [
      { id: "platform", selected: [" macOS "] },
      { id: "features", selected: [], custom: "自定义补充" },
    ],
  });

  drafts = toggleInteractionSkip(drafts, single);
  assert.deepEqual(buildInteractionAnswer(interaction(), drafts), {
    answers: [
      { id: "platform", selected: [] },
      { id: "features", selected: [], custom: "自定义补充" },
    ],
  });
});

test("pending requests are ordered by arrival and resolved status is read-only copy", () => {
  const pending = interaction({ id: "later", createdAt: 200 });
  const answered = interaction({ id: "older", state: "answered", createdAt: 100 });
  const cancelled = interaction({ id: "newer", state: "cancelled", createdAt: 300 });
  const all = [answered, pending, cancelled];

  assert.deepEqual(pendingInteractions(all).map((item) => item.id), ["later"]);
  assert.equal(latestResolvedInteraction(all)?.id, "newer");

  assert.equal(interactionStatusCopy(answered, "DeepSeek Harness").message.includes("等待确认"), true);
  const confirmed = interactionStatusCopy(
    { ...answered, state: "confirmed" },
    "DeepSeek Harness",
  );
  assert.match(confirmed.message, /已确认收到/);
  assert.match(confirmed.message, /是否执行以宿主的后续记录为准/);
  assert.equal(interactionStatusCopy({ ...answered, state: "failed" }).eyebrow, "宿主未接收");
  assert.match(interactionStatusCopy({ ...answered, state: "cancelled" }).message, /没有使用/);
  assert.match(interactionStatusCopy({ ...answered, state: "expired" }).message, /没有提交/);
});
