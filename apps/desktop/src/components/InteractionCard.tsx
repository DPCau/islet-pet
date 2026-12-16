import { useEffect, useState } from "react";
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
import type { Interaction, InteractionAnswer, Session } from "../lib/types";
import { ChatIcon, CheckIcon, ShieldIcon, WrenchIcon } from "./Icons";

interface Props {
  interaction: Interaction;
  session?: Session;
  queueCount: number;
  busy: boolean;
  onSubmit: (answer: InteractionAnswer) => void;
  onError: (message: string) => void;
}

function SourceLine({ interaction, session }: Pick<Props, "interaction" | "session">) {
  const title = interaction.title || session?.title;
  return (
    <div className="interaction-source">
      <span className="host-chip">{HOST_LABEL[interaction.host]}</span>
      {title && <span className="interaction-source-title">{title}</span>}
    </div>
  );
}

function StatusCard({
  interaction,
  session,
  queueCount,
}: Pick<Props, "interaction" | "session" | "queueCount">) {
  const copy = interactionStatusCopy(interaction, HOST_LABEL[interaction.host]);
  const Icon = interaction.kind === "permission" ? ShieldIcon : ChatIcon;
  const label =
    interaction.kind === "permission"
      ? interaction.permission?.toolName || "工具授权"
      : interaction.questions[0]?.question || "等待回答";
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
  return (
    <div className="interaction-queue">
      另有 {count} 个待处理请求，提交后按到达顺序继续。
    </div>
  );
}

export function InteractionCard({
  interaction,
  session,
  queueCount,
  busy,
  onSubmit,
  onError,
}: Props) {
  const [drafts, setDrafts] = useState<InteractionDrafts>(() =>
    createInteractionDrafts(interaction),
  );

  useEffect(() => {
    setDrafts(createInteractionDrafts(interaction));
  }, [interaction.id, interaction.createdAt]);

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
      <div className="prompt-card interaction-card" role="alertdialog" aria-label="请求你的授权">
        <SourceLine interaction={interaction} session={session} />
        <div className="prompt-eyebrow">
          <ShieldIcon />
          请求你的授权
        </div>
        <div className="permission-tool">
          <WrenchIcon />
          <span>{permission?.toolName || "未知工具"}</span>
        </div>
        <div className="permission-question">
          {permission?.reason || "是否允许本次工具调用？"}
        </div>
        <div className="permission-actions">
          <button
            type="button"
            className="permission-allow"
            disabled={busy}
            onClick={() => submit({ decision: "allow-once" })}
          >
            允许一次
          </button>
          <button
            type="button"
            className="permission-reject"
            disabled={busy}
            onClick={() => submit({ decision: "reject" })}
          >
            拒绝
          </button>
        </div>
        <div className="interaction-note">
          只对这一次请求生效，不会记住你的选择。是否执行以 {HOST_LABEL[interaction.host]} 的后续记录为准。
        </div>
        {queueCount > 0 && <QueueNote count={queueCount} />}
      </div>
    );
  }

  const answer = buildInteractionAnswer(interaction, drafts);
  const answeredCount = interaction.questions.filter((question) =>
    isQuestionAnswered(drafts[question.id]),
  ).length;

  return (
    <div className="prompt-card interaction-card" role="alertdialog" aria-label="需要你的回答">
      <SourceLine interaction={interaction} session={session} />
      <div className="prompt-eyebrow">
        <ChatIcon />
        需要你的回答
      </div>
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
              <legend className="interaction-question-header">
                <span className="interaction-question-index">
                  {String(index + 1).padStart(2, "0")}
                </span>
                {question.header || `问题 ${index + 1}`}
              </legend>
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
                <div className="interaction-hint">可多选，也可以补充自己的回答。</div>
              )}
              {question.allowOther && (
                <form
                  className="prompt-other interaction-other"
                  onSubmit={(event) => event.preventDefault()}
                >
                  <input
                    value={draft.custom}
                    onChange={(event) =>
                      setDrafts((current) =>
                        editInteractionCustom(current, question, event.target.value),
                      )
                    }
                    placeholder="或者输入其他回答…"
                    maxLength={4000}
                    aria-label={`问题 ${index + 1} 的其他回答`}
                  />
                </form>
              )}
              <div className="interaction-question-footer">
                <button
                  type="button"
                  className={`interaction-skip ${draft.skipped ? "active" : ""}`}
                  aria-pressed={draft.skipped}
                  disabled={busy}
                  onClick={() =>
                    setDrafts((current) => toggleInteractionSkip(current, question))
                  }
                >
                  {draft.skipped ? "已跳过 · 取消" : "跳过此题"}
                </button>
                {draft.skipped && (
                  <span className="interaction-skip-note">将不回答此题</span>
                )}
              </div>
            </fieldset>
          );
        })}
      </div>
      <div className="interaction-submit-row">
        <span className="interaction-progress">
          已回答 {answeredCount}/{interaction.questions.length}
        </span>
        <button
          type="button"
          className="interaction-submit"
          disabled={!answer || busy}
          onClick={() => answer && submit(answer)}
        >
          {busy ? "提交中…" : "提交回答"}
        </button>
      </div>
      {queueCount > 0 && <QueueNote count={queueCount} />}
    </div>
  );
}
