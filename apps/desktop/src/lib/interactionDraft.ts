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

export function interactionStatusCopy(interaction: Interaction, hostLabel = "宿主", t: import("./i18n").Translator = (key, ...args) => key.replace(/\{(\d+)\}/g, (_, i) => String(args[Number(i)]))): {
  eyebrow: string;
  message: string;
} {
  const host = hostLabel;
  const permission = interaction.kind === "permission";
  switch (interaction.state) {
    case "answered":
      return { eyebrow: t("等待宿主确认"), message: permission ? t("{0} 已收到你的决定，正在等待确认…", host) : t("{0} 已收到你的回答，正在等待确认…", host) };
    case "confirmed":
      return { eyebrow: t("宿主已确认"), message: permission ? t("{0} 已确认收到你的决定。是否执行以宿主的后续记录为准。", host) : t("{0} 已确认收到你的回答。是否执行以宿主的后续记录为准。", host) };
    case "cancelled":
      return { eyebrow: t("请求已取消"), message: permission ? t("{0} 已取消这个请求，没有使用你的决定。", host) : t("{0} 已取消这个请求，没有使用你的回答。", host) };
    case "expired":
      return { eyebrow: t("请求已超时"), message: permission ? t("超时前没有提交决定。") : t("超时前没有提交回答。") };
    case "failed":
      return { eyebrow: t("宿主未接收"), message: permission ? t("{0} 没有接收这次决定。", host) : t("{0} 没有接收这次回答。", host) };
    default:
      return { eyebrow: t("等待处理"), message: t("这个请求正在等待你的操作。") };
  }
}
