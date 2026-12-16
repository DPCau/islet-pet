import type {
  Interaction,
  InteractionAnswer,
  InteractionQuestion,
} from "./types";

export interface InteractionDraft {
  selected: string[];
  custom: string;
  skipped: boolean;
}

export type InteractionDrafts = Record<string, InteractionDraft>;

const EMPTY_DRAFT: InteractionDraft = { selected: [], custom: "", skipped: false };

export function createInteractionDrafts(interaction: Interaction): InteractionDrafts {
  return Object.fromEntries(
    interaction.questions.map((question) => [question.id, { ...EMPTY_DRAFT, selected: [] }]),
  );
}

function draftFor(drafts: InteractionDrafts, question: InteractionQuestion): InteractionDraft {
  return drafts[question.id] ?? EMPTY_DRAFT;
}

export function chooseInteractionOption(
  drafts: InteractionDrafts,
  question: InteractionQuestion,
  label: string,
): InteractionDrafts {
  const draft = draftFor(drafts, question);
  if (question.multiSelect) {
    const selected = draft.selected.includes(label)
      ? draft.selected.filter((item) => item !== label)
      : [...draft.selected, label];
    return {
      ...drafts,
      [question.id]: { ...draft, selected, skipped: false },
    };
  }
  return {
    ...drafts,
    [question.id]: { selected: [label], custom: "", skipped: false },
  };
}

export function editInteractionCustom(
  drafts: InteractionDrafts,
  question: InteractionQuestion,
  text: string,
): InteractionDrafts {
  const draft = draftFor(drafts, question);
  const hasText = text.trim().length > 0;
  return {
    ...drafts,
    [question.id]: {
      ...draft,
      custom: text,
      selected: !question.multiSelect && hasText ? [] : draft.selected,
      skipped: hasText ? false : draft.skipped,
    },
  };
}

export function toggleInteractionSkip(
  drafts: InteractionDrafts,
  question: InteractionQuestion,
): InteractionDrafts {
  const draft = draftFor(drafts, question);
  if (draft.skipped) {
    return { ...drafts, [question.id]: { selected: [], custom: "", skipped: false } };
  }
  return { ...drafts, [question.id]: { selected: [], custom: "", skipped: true } };
}

export function isQuestionAnswered(draft: InteractionDraft | undefined): boolean {
  if (!draft) return false;
  return draft.skipped || draft.selected.length > 0 || draft.custom.trim().length > 0;
}

/** Return null until every question has an explicit choice, answer, or skip. */
export function buildInteractionAnswer(
  interaction: Interaction,
  drafts: InteractionDrafts,
): InteractionAnswer | null {
  const answers = [];
  for (const question of interaction.questions) {
    const draft = drafts[question.id];
    if (!isQuestionAnswered(draft)) return null;
    const selected = draft!.skipped ? [] : [...draft!.selected];
    const custom = draft!.skipped ? "" : draft!.custom.trim();
    if (!question.multiSelect && custom) selected.length = 0;
    answers.push({
      id: question.id,
      selected,
      ...(custom ? { custom } : {}),
    });
  }
  return answers.length > 0 ? { answers } : null;
}

export function pendingInteractions(interactions: Interaction[] | undefined): Interaction[] {
  return (interactions ?? []).filter((interaction) => interaction.state === "pending");
}

export function latestResolvedInteraction(
  interactions: Interaction[] | undefined,
): Interaction | undefined {
  return (interactions ?? [])
    .filter((interaction) => interaction.state !== "pending")
    .sort((a, b) => b.createdAt - a.createdAt || b.id.localeCompare(a.id))[0];
}

export function interactionStatusCopy(interaction: Interaction, hostLabel = "宿主"): {
  eyebrow: string;
  message: string;
} {
  const host = hostLabel;
  switch (interaction.state) {
    case "answered":
      return {
        eyebrow: "等待宿主确认",
        message: `${host} 已收到你的${interaction.kind === "permission" ? "决定" : "回答"}，正在等待确认…`,
      };
    case "confirmed":
      return {
        eyebrow: "宿主已确认",
        message: `${host} 已确认收到你的${interaction.kind === "permission" ? "决定" : "回答"}。是否执行以宿主的后续记录为准。`,
      };
    case "cancelled":
      return {
        eyebrow: "请求已取消",
        message: `${host} 已取消这个请求，没有使用你的${interaction.kind === "permission" ? "决定" : "回答"}。`,
      };
    case "expired":
      return {
        eyebrow: "请求已超时",
        message: `超时前没有提交${interaction.kind === "permission" ? "决定" : "回答"}。`,
      };
    case "failed":
      return {
        eyebrow: "宿主未接收",
        message: `${host} 没有接收这次${interaction.kind === "permission" ? "决定" : "回答"}。`,
      };
    default:
      return { eyebrow: "等待处理", message: "这个请求正在等待你的操作。" };
  }
}
