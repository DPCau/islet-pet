import { useTranslation } from "../lib/useLocalization";
import { useEffect, useRef, useState } from "react";
import {
  buildInteractionAnswer,
  chooseInteractionOption,
  createInteractionDrafts,
  editInteractionCustom,
  interactionStatusCopy,
  isQuestionAnswered,
  toggleInteractionSkip,
  type InteractionDrafts,
} from "../lib/interactionDraft";
import { HOST_LABEL } from "../lib/hostLabels";
import type { BoardHandoff, Interaction, InteractionAnswer, Session } from "../lib/types";
import { ChatIcon, CheckIcon, ShieldIcon, WrenchIcon } from "./Icons";

export interface SavedInteractionDraft {
  drafts: InteractionDrafts;
  conflicts: Record<string, string[]>;
  handoff?: BoardHandoff;
}

interface Props {
  interaction: Interaction;
  handoff?: BoardHandoff | null;
  savedDraft?: SavedInteractionDraft;
  onDraftChange?: (draft: SavedInteractionDraft) => void;
  session?: Session;
  queueCount: number;
  busy: boolean;
  onSubmit: (answer: InteractionAnswer) => void;
  onError: (message: string) => void;
}

function SourceLine({ interaction, session }: Pick<Props, "interaction" | "session">) {
  const { t } = useTranslation();
  // A matching pending session already names the source in the island header.
  if (interaction.state === "pending" && session && (!interaction.title || interaction.title === session.title)) {
    return null;
  }
  const title = interaction.title || session?.title;
  return (
    <div className="interaction-source">
      <span className="host-chip">{(interaction.host === "generic" ? t("通用 Agent") : HOST_LABEL[interaction.host])}</span>
      {title && <span className="interaction-source-title">{title}</span>}
    </div>
  );
}

function StatusCard({
  interaction,
  session,
  queueCount,
}: Pick<Props, "interaction" | "session" | "queueCount">) {
  const { t } = useTranslation();
  const copy = interactionStatusCopy(interaction, interaction.host === "generic" ? t("通用 Agent") : HOST_LABEL[interaction.host], t);
  const Icon = interaction.kind === "permission" ? ShieldIcon : ChatIcon;
  const label =
    interaction.kind === "permission"
      ? interaction.permission?.toolName || t("工具授权")
      : interaction.questions[0]?.question || t("等待回答");
  return (
    <div
      className={`prompt-card interaction-card interaction-status ${interaction.state}`}
      role="status"
      aria-live="polite"
    >
      <SourceLine interaction={interaction} session={session} />
      <div className="interaction-status-head">
        <span className="interaction-status-icon">
          <Icon />
        </span>
        <div>
          <div className="prompt-eyebrow">{copy.eyebrow}</div>
          <div className="interaction-status-message">{copy.message}</div>
        </div>
      </div>
      <div className="interaction-status-subject">{label}</div>
      {queueCount > 0 && <QueueNote count={queueCount} />}
    </div>
  );
}

function QueueNote({ count }: { count: number }) {
  const { t } = useTranslation();
  return (
    <div className="interaction-queue">
      {t("另有 {0} 个待处理请求，提交后按到达顺序继续。", count)}</div>
  );
}

export function InteractionCard({
  interaction,
  handoff,
  savedDraft,
  onDraftChange,
  session,
  queueCount,
  busy,
  onSubmit,
  onError,
}: Props) {
  const { t } = useTranslation();
  const input = useRef<HTMLInputElement>(null);
  const [initialDrafts] = useState(() => createInteractionDrafts(interaction));
  const drafts = savedDraft?.drafts ?? initialDrafts;
  const conflicts = savedDraft?.conflicts ?? {};
  const setDrafts = (update: (current: InteractionDrafts) => InteractionDrafts) => {
    onDraftChange?.({ drafts: update(drafts), conflicts, handoff: savedDraft?.handoff });
  };
  useEffect(() => {
    if (!handoff) return;
    if (savedDraft?.handoff !== handoff) {
      const next = { ...drafts };
      const differing = { ...conflicts };
      for (const { id, selected } of handoff.selections) {
        if (!selected.length || !next[id]) continue;
        const draft = next[id];
        delete differing[id];
        if (isQuestionAnswered(draft)) {
          if (draft.custom || draft.skipped || selected.length !== draft.selected.length ||
              selected.some((label) => !draft.selected.includes(label))) differing[id] = selected;
        } else next[id] = { ...draft, selected };
      }
      onDraftChange?.({ drafts: next, conflicts: differing, handoff });
    }
    const frame = requestAnimationFrame(() => {
      input.current?.scrollIntoView({ block: "nearest" });
      input.current?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [handoff]);

  if (interaction.state !== "pending") {
    return (
      <StatusCard
        interaction={interaction}
        session={session}
        queueCount={queueCount}
      />
    );
  }

  const submit = (answer: InteractionAnswer) => {
    if (busy) return;
    try {
      onSubmit(answer);
    } catch (error) {
      onError(String(error));
    }
  };

  if (interaction.kind === "permission") {
    const permission = interaction.permission;
    return (
      <div className="prompt-card interaction-card" role="alertdialog" aria-label={t("请求你的授权")}>
        <SourceLine interaction={interaction} session={session} />
        <div className="prompt-eyebrow">
          <ShieldIcon />
          {t("请求你的授权")}</div>
        <div className="permission-tool">
          <WrenchIcon />
          <span>{permission?.toolName || t("未知工具")}</span>
        </div>
        <div className="permission-question">
          {permission?.reason || t("是否允许本次工具调用？")}
        </div>
        <div className="permission-actions">
          <button
            type="button"
            className="permission-allow"
            disabled={busy}
            onClick={() => submit({ decision: "allow-once" })}
          >
            {t("允许一次")}</button>
          <button
            type="button"
            className="permission-reject"
            disabled={busy}
            onClick={() => submit({ decision: "reject" })}
          >
            {t("拒绝")}</button>
        </div>
        <div className="interaction-note">
          {t("只对这一次请求生效，不会记住你的选择。是否执行以 {0} 的后续记录为准。", interaction.host === "generic" ? t("通用 Agent") : HOST_LABEL[interaction.host])}</div>
        {queueCount > 0 && <QueueNote count={queueCount} />}
      </div>
    );
  }

  const answer = buildInteractionAnswer(interaction, drafts);
  const answeredCount = interaction.questions.filter((question) =>
    isQuestionAnswered(drafts[question.id]),
  ).length;

  return (
    <div className="prompt-card interaction-card" role="alertdialog" aria-label={t("需要你的回答")}>
      <SourceLine interaction={interaction} session={session} />
      <div className="prompt-eyebrow">
        <ChatIcon />
        {t("需要你的回答")}</div>
      <div className="interaction-questions">
        {interaction.questions.map((question, index) => {
          const draft = drafts[question.id] ?? {
            selected: [],
            custom: "",
            skipped: false,
          };
          return (
            <fieldset
              className={`interaction-question ${draft.skipped ? "skipped" : ""}`}
              key={question.id}
              disabled={busy}
            >
              {(question.header || interaction.questions.length > 1) && (
                <legend className="interaction-question-header">
                  {interaction.questions.length > 1 && <span>{t("第 {0} 题", index + 1)}</span>}
                  {question.header}
                </legend>
              )}
              <div className="prompt-question">{question.question}</div>
              {question.detail && (
                <div className="interaction-detail">{question.detail}</div>
              )}
              {question.options.length > 0 && (
                <div className="prompt-options">
                  {question.options.map((option, optionIndex) => {
                    const selected = draft.selected.includes(option.label);
                    return (
                      <button
                        key={`${option.label}-${optionIndex}`}
                        type="button"
                        className={`prompt-option ${selected ? "selected" : ""}`}
                        aria-pressed={selected}
                        disabled={busy}
                        onClick={() =>
                          setDrafts((current) =>
                            chooseInteractionOption(current, question, option.label),
                          )
                        }
                      >
                        <span className="prompt-option-label">
                          <span className="prompt-option-key">
                            {selected && question.multiSelect ? (
                              <CheckIcon />
                            ) : (
                              optionIndex + 1
                            )}
                          </span>
                          {option.label}
                        </span>
                        {option.description && (
                          <span className="prompt-option-desc">{option.description}</span>
                        )}
                      </button>
                    );
                  })}
                </div>
              )}
              {question.multiSelect && question.options.length > 0 && (
                <div className="interaction-hint">{t("可多选，也可以补充自己的回答。")}</div>
              )}
              {conflicts[question.id] && (
                <div className="interaction-note">
                  <p>{t("板端选择：")}{conflicts[question.id].join("、")}</p>
                  {[false, true].map((useBoard) => <button key={String(useBoard)} type="button" className="ghost-btn"
                    onClick={() => {
                      const next = { ...conflicts };
                      delete next[question.id];
                      onDraftChange?.({ ...savedDraft, conflicts: next, drafts: useBoard
                        ? { ...drafts, [question.id]: { selected: conflicts[question.id], custom: "", skipped: false } }
                        : drafts });
                    }}>
                    {useBoard ? t("采用板端选择") : t("保留电脑草稿")}
                  </button>)}
                </div>
              )}
              {question.allowOther && (
                <form
                  className="prompt-other interaction-other"
                  onSubmit={(event) => event.preventDefault()}
                >
                  <input
                    ref={handoff?.questionId === question.id ? input : undefined}
                    value={draft.custom}
                    onChange={(event) =>
                      setDrafts((current) =>
                        editInteractionCustom(current, question, event.target.value),
                      )
                    }
                    placeholder={t("或者输入其他回答…")}
                    maxLength={4000}
                    aria-label={t("问题 {0} 的其他回答", index + 1)}
                  />
                </form>
              )}
              {(interaction.host === "dsh" || interaction.host === "generic") && <div className="interaction-question-footer">
                <button
                  type="button"
                  className={`interaction-skip ${draft.skipped ? "active" : ""}`}
                  aria-pressed={draft.skipped}
                  disabled={busy}
                  onClick={() =>
                    setDrafts((current) => toggleInteractionSkip(current, question))
                  }
                >
                  {draft.skipped ? t("已跳过 · 取消") : t("跳过此题")}
                </button>
                {draft.skipped && (
                  <span className="interaction-skip-note">{t("将不回答此题")}</span>
                )}
              </div>}
            </fieldset>
          );
        })}
      </div>
      <div className="interaction-submit-row">
        <span className="interaction-progress">
          {t("已回答 {0}/{1}", answeredCount, interaction.questions.length)}
        </span>
        <button
          type="button"
          className="interaction-submit"
          disabled={!answer || busy || Object.keys(conflicts).length > 0}
          onClick={() => answer && submit(answer)}
        >
          {busy ? t("提交中…") : t("提交回答")}
        </button>
      </div>
      {queueCount > 0 && <QueueNote count={queueCount} />}
    </div>
  );
}
