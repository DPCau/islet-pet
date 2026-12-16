import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { latestResolvedInteraction, pendingInteractions } from "../lib/interactionDraft";
import { HOST_LABEL } from "../lib/hostLabels";
import { useSnapshot } from "../lib/useSnapshot";
import type {
  ActivityItem,
  Interaction,
  InteractionAnswer,
  PendingPrompt,
  Session,
  SessionStatus,
} from "../lib/types";
import { InteractionCard } from "../components/InteractionCard";
import {
  ChatIcon,
  ChevronDown,
  ChevronUp,
  SettingsIcon,
  ShieldIcon,
  SparkleIcon,
} from "../components/Icons";

const SURFACE_LABEL: Record<string, string> = {
  cli: "CLI",
  desktop: "Desktop",
  ide: "IDE",
};

const STATUS_LABEL: Record<SessionStatus, string> = {
  idle: "空闲",
  working: "工作中",
  waiting_input: "等你回答",
  waiting_permission: "等你授权",
  failed: "出错了",
  ended: "已结束",
};

function statusClass(session?: Session): "idle" | "working" | "waiting" | "failed" {
  if (!session) return "idle";
  if (
    session.pending ||
    session.status === "waiting_input" ||
    session.status === "waiting_permission"
  ) {
    return "waiting";
  }
  if (session.status === "failed") return "failed";
  if (session.status === "working") return "working";
  return "idle";
}

function fmtTime(ts: number): string {
  try {
    return new Intl.DateTimeFormat("zh-CN", {
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
    }).format(new Date(ts));
  } catch {
    return "";
  }
}

function timelineClass(item: ActivityItem): string {
  if (item.kind === "turn.failed") return "failed";
  if (item.kind === "turn.cancelled") return "cancelled";
  if (item.kind === "question.requested" || item.kind === "permission.requested") return "waiting";
  return "";
}

function progressText(session: Session): string | null {
  if (session.status !== "working" || session.progress == null) return null;
  return `${Math.round(session.progress * 100)}%`;
}

export function Island() {
  const { snapshot, ready, error } = useSnapshot();
  const [expanded, setExpanded] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [other, setOther] = useState("");
  const [multi, setMulti] = useState<string[]>([]);
  const [toast, setToast] = useState<string | null>(null);
  const [interactionBusy, setInteractionBusy] = useState(false);
  const panelRef = useRef<HTMLDivElement>(null);
  const autoOpened = useRef(false);
  const toastTimer = useRef<number | undefined>(undefined);

  const active = snapshot.sessions[0];
  const pending = active?.pending;
  const queuedInteractions = pendingInteractions(snapshot.interactions);
  const pendingInteraction = queuedInteractions[0];
  const resolvedInteraction = latestResolvedInteraction(snapshot.interactions);
  const interactionSession = (interaction?: Interaction) =>
    interaction
      ? snapshot.sessions.find(
          (session) =>
            session.host === interaction.host && session.id === interaction.sessionId,
        )
      : undefined;
  const pendingInteractionSession = interactionSession(pendingInteraction);
  const headerSession = pendingInteraction ? pendingInteractionSession ?? active : active;
  const focusedHost = pendingInteraction ? pendingInteraction.host : headerSession?.host;
  const orb = statusClass(active);

  const showToast = (text: string) => {
    setToast(text);
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 2800);
  };

  useEffect(() => {
    if (!ready) return;
    if (
      !autoOpened.current &&
      (snapshot.sessions.some((s) => s.pending) ||
        (snapshot.interactions ?? []).some((interaction) => interaction.state === "pending"))
    ) {
      autoOpened.current = true;
      setExpanded(true);
    }
  }, [ready, snapshot]);

  useEffect(() => {
    setMulti([]);
    setOther("");
  }, [pending?.eventId]);

  useEffect(() => {
    if (!expanded) {
      void api.islandSize(180, 40).catch(() => undefined);
      return;
    }
    const el = panelRef.current;
    if (!el) return;
    const apply = () => {
      const height = Math.ceil(el.getBoundingClientRect().height + 12);
      void api.islandSize(400, Math.max(140, height)).catch(() => undefined);
    };
    apply();
    const ro = new ResizeObserver(apply);
    ro.observe(el);
    return () => ro.disconnect();
  }, [expanded]);

  useEffect(() => {
    if (expanded && snapshot.unread > 0) {
      void api.markRead().catch(() => undefined);
    }
  }, [expanded, snapshot.unread]);

  const expand = () => {
    setExpanded(true);
  };

  const answer = async (prompt: PendingPrompt, value: unknown) => {
    setBusy(prompt.eventId);
    try {
      await api.answer(prompt.eventId, value);
      setOther("");
      setMulti([]);
    } catch (e) {
      showToast(String(e));
    } finally {
      setBusy(null);
    }
  };

  const choose = (prompt: PendingPrompt, label: string, value?: string) => {
    if (prompt.kind === "permission.requested") {
      void answer(prompt, { decision: value ?? (label === "允许" ? "allow" : "deny") });
      return;
    }
    if (prompt.multiSelect) {
      setMulti((prev) =>
        prev.includes(label) ? prev.filter((item) => item !== label) : [...prev, label],
      );
      return;
    }
    void answer(prompt, { answer: value ?? label });
  };

  const submitOther = (prompt: PendingPrompt) => {
    const text = other.trim();
    if (!text) return;
    void answer(prompt, { answer: text });
  };

  const submitMulti = (prompt: PendingPrompt) => {
    if (multi.length === 0) return;
    void answer(prompt, { answer: multi });
  };

  const answerInteraction = async (answer: InteractionAnswer) => {
    if (!pendingInteraction || interactionBusy) return;
    setInteractionBusy(true);
    try {
      await api.answerInteraction(pendingInteraction.id, answer);
    } catch (e) {
      showToast(String(e));
    } finally {
      setInteractionBusy(false);
    }
  };

  const collapseText = !active
    ? "待命中"
    : pendingInteraction
      ? pendingInteraction.kind === "question"
        ? "等你回答"
        : "等你授权"
      : pending
      ? pending.kind === "question.requested"
        ? "等你回答"
        : "等你授权"
      : STATUS_LABEL[active.status];

  if (!expanded) {
    return (
      <div className="island-window">
        <button
          type="button"
          className="island-collapsed"
          onClick={expand}
          aria-label="展开 Islet Pet 灵动岛"
        >
          <span className={`status-orb ${orb}`} />
          <span className="island-title">
            <span className="island-host">
              {focusedHost ? HOST_LABEL[focusedHost] : "ISLET"}
            </span>
            <span className="island-state">{collapseText}</span>
          </span>
          <span className="island-meta">
            {active?.status === "working" && active.progress != null && (
              <span className="mini-progress" aria-hidden>
                <i style={{ width: `${Math.round(active.progress * 100)}%` }} />
              </span>
            )}
            {snapshot.unread > 0 && (
              <span className="unread-dot">{snapshot.unread > 9 ? "9+" : snapshot.unread}</span>
            )}
            <ChevronDown className="island-chevron" />
          </span>
        </button>
      </div>
    );
  }

  const progress = active ? progressText(active) : null;
  const showIndeterminate = active?.status === "working" && active.progress == null;

  return (
    <div className="island-window">
      <div className="island-panel" ref={panelRef}>
        <div className="island-header">
          <span className={`status-orb ${orb}`} />
          <div className="island-header-main">
            <div className="island-header-title">
              {headerSession
                ? headerSession.title || headerSession.activity || "AI 会话"
                : "Islet Pet"}
            </div>
            <div className="island-header-sub">
              {headerSession ? (
                <>
                  <span className="host-chip">{HOST_LABEL[headerSession.host]}</span>
                  <span>{SURFACE_LABEL[headerSession.surface] ?? headerSession.surface}</span>
                  <span>·</span>
                  <span>{STATUS_LABEL[headerSession.status]}</span>
                </>
              ) : (
                <span>兼容但不依赖任何 AI 宿主</span>
              )}
            </div>
          </div>
          <button
            type="button"
            className="icon-btn"
            onClick={() => setExpanded(false)}
            aria-label="收起"
          >
            <ChevronUp />
          </button>
        </div>

        <div className="island-body">
          {pendingInteraction ? (
            <InteractionCard
              key={pendingInteraction.id}
              interaction={pendingInteraction}
              session={pendingInteractionSession}
              queueCount={queuedInteractions.length - 1}
              busy={interactionBusy}
              onSubmit={(answer) => void answerInteraction(answer)}
              onError={showToast}
            />
          ) : pending ? (
            <div className="prompt-card" role="alertdialog" aria-label={pending.title}>
              <div className="prompt-eyebrow">
                {pending.kind === "question.requested" ? <ChatIcon /> : <ShieldIcon />}
                {pending.kind === "question.requested" ? "需要你的回答" : "请求你的授权"}
              </div>
              <div className="prompt-question">{pending.question}</div>
              <div className="prompt-options">
                {pending.options.map((option, index) => {
                  const selected = multi.includes(option.label);
                  return (
                    <button
                      key={`${option.label}-${index}`}
                      type="button"
                      className="prompt-option"
                      style={selected ? { borderColor: "var(--mint)", background: "rgba(124,242,212,.1)" } : undefined}
                      disabled={busy === pending.eventId}
                      onClick={() => choose(pending, option.label, option.value)}
                    >
                      <span className="prompt-option-label">
                        <span className="prompt-option-key">{index + 1}</span>
                        {option.label}
                      </span>
                      {option.description && (
                        <span className="prompt-option-desc">{option.description}</span>
                      )}
                    </button>
                  );
                })}
              </div>
              {pending.multiSelect && (
                <div className="prompt-other">
                  <button
                    type="button"
                    style={{ width: "100%" }}
                    disabled={multi.length === 0 || busy === pending.eventId}
                    onClick={() => submitMulti(pending)}
                  >
                    提交选择（{multi.length}）
                  </button>
                </div>
              )}
              {pending.allowOther && (
                <form
                  className="prompt-other"
                  onSubmit={(event) => {
                    event.preventDefault();
                    submitOther(pending);
                  }}
                >
                  <input
                    value={other}
                    onChange={(event) => setOther(event.target.value)}
                    placeholder="或者输入其他回答…"
                    maxLength={300}
                    aria-label="其他回答"
                  />
                  <button type="submit" disabled={!other.trim() || busy === pending.eventId}>
                    发送
                  </button>
                </form>
              )}
            </div>
          ) : resolvedInteraction ? (
            <InteractionCard
              key={resolvedInteraction.id}
              interaction={resolvedInteraction}
              session={interactionSession(resolvedInteraction)}
              queueCount={0}
              busy={false}
              onSubmit={() => undefined}
              onError={showToast}
            />
          ) : active ? (
            <div className={`state-card ${active.status === "working" ? "active" : ""}`}>
              <div className="state-top">
                <span
                  className={`state-label ${
                    active.status === "failed" ? "failed" : active.status === "working" ? "" : "waiting"
                  }`}
                >
                  {active.status === "working"
                    ? "正在进行"
                    : active.status === "failed"
                      ? "任务失败"
                      : active.status === "idle"
                        ? "已就绪"
                        : STATUS_LABEL[active.status]}
                </span>
                {progress && <span className="state-time">{progress}</span>}
                {!progress && <span className="state-time">{fmtTime(active.lastEventAt)}</span>}
              </div>
              <div className="state-message">
                {active.activity || active.message || active.title || "等待下一步指令"}
              </div>
              {active.cwd && (
                <div className="state-cwd" title={active.cwd}>
                  {active.cwd}
                </div>
              )}
              {active.status === "working" && (
                <div className={`progress-track ${showIndeterminate ? "indeterminate" : ""}`}>
                  <i
                    style={{
                      width: `${Math.max(4, Math.round((active.progress ?? 0) * 100))}%`,
                    }}
                  />
                </div>
              )}
            </div>
          ) : (
            <div className="empty-state">
              <div className="empty-orb">
                <SparkleIcon />
              </div>
              <div className="empty-title">{error ? "暂时连接不到本地服务" : "安静得像退潮后的海"}</div>
              <div className="empty-sub">
                {error
                  ? "请从桌面应用中打开这个窗口。"
                  : "没有 AI 在忙。可以先去「设置 → 接入」勾选宿主，或者用下面的演示看看灵动岛的样子。"}
              </div>
              <div className="demo-row">
                {(
                  [
                    ["开始任务", "prompt"],
                    ["提问", "question"],
                    ["授权", "permission"],
                    ["完成", "complete"],
                    ["失败", "fail"],
                  ] as const
                ).map(([label, kind]) => (
                  <button
                    key={kind}
                    type="button"
                    className="demo-chip"
                    onClick={() => void api.demo(kind).catch((e) => showToast(String(e)))}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>
          )}

          {snapshot.recent.length > 0 && (
            <div className="timeline">
              <div className="timeline-head">
                <span className="timeline-title">最近动态</span>
                <span className="timeline-count">{snapshot.recent.length} 条</span>
              </div>
              {snapshot.recent
                .slice(-4)
                .reverse()
                .map((item) => (
                  <div className="timeline-row" key={item.id}>
                    <span className={`timeline-dot ${timelineClass(item)}`} />
                    <span className="timeline-text">{item.text}</span>
                    <span className="timeline-time">{fmtTime(item.ts)}</span>
                  </div>
                ))}
            </div>
          )}
        </div>

        <div className="island-footer">
          <button
            type="button"
            className="ghost-btn"
            onClick={() => void api.openSettings().catch((e) => showToast(String(e)))}
          >
            <SettingsIcon />
            设置
          </button>
          {active && (
            <button
              type="button"
              className="ghost-btn"
              onClick={() => void api.demo("progress").catch((e) => showToast(String(e)))}
            >
              <SparkleIcon />
              演示推进
            </button>
          )}
          <span className="footer-spacer" />
          <button
            type="button"
            className="ghost-btn primary"
            onClick={() => setExpanded(false)}
          >
            收起
          </button>
        </div>
      </div>
      {toast && <div className="toast error">{toast}</div>}
    </div>
  );
}
