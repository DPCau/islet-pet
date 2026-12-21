/// <reference types="vite/client" />
import { translateDiagnostic } from "../lib/i18n";
import { useTranslation } from "../lib/useLocalization";
import { listen } from "@tauri-apps/api/event";
import type { BoardHandoff } from "../lib/types";
import { useEffect, useRef, useState } from "react";
import { api, isTauri, nativeMacWindows, onIslandPresentation } from "../lib/api";
import { latestResolvedInteraction, pendingInteractions } from "../lib/interactionDraft";
import { HOST_LABEL, agentIcon } from "../lib/hostLabels";
import { useSettings } from "../lib/useSettings";
import { useSnapshot } from "../lib/useSnapshot";
import type {
  ActivityItem,
  Interaction,
  InteractionAnswer,
  IslandPresentation,
  IslandStatus,
  PendingPrompt,
  Session,
  SessionStatus,
} from "../lib/types";
import { InteractionCard, type SavedInteractionDraft } from "../components/InteractionCard";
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

const requestKey = (host: string, session: string, id: string, created: number) =>
  JSON.stringify([host, session, id, created]);
const EMPTY_LEGACY_DRAFT = { other: "", multi: [] as string[], board: [] as string[] };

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

function fmtTime(ts: number, locale: string): string {
  try {
    return new Intl.DateTimeFormat(locale, {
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

const INITIAL_PRESENTATION: IslandPresentation = {
  revision: 0,
  motion: "off",
  open: false,
  attached: false,
  headerHeight: 0,
  cameraLeft: 0,
  cameraRight: 0,
};

function CollapsedIsland({ status, hidden, onExpand }: {
  status?: IslandStatus;
  hidden: boolean;
  onExpand: () => void;
}) {
  const { t } = useTranslation();
  const { settings } = useSettings();
  const both = Boolean(status?.work && status?.pending);
  const seen = useRef<string[]>([]);
  const [cycle, setCycle] = useState({ start: 0, work: false });
  useEffect(() => {
    const ids = status?.pendingIds.map((id) => JSON.stringify(id)) ?? [];
    if (ids.some((id) => !seen.current.includes(id))) {
      setCycle({ start: performance.now(), work: false });
    }
    seen.current = ids;
  }, [status?.pendingIds]);
  useEffect(() => {
    if (!both) {
      if (cycle.start || cycle.work) setCycle({ start: 0, work: false });
      return;
    }
    if (!cycle.start) {
      setCycle({ start: performance.now(), work: false });
      return;
    }
    const remaining = settings.islandRotationSeconds * 1000 - (performance.now() - cycle.start);
    const timer = window.setTimeout(() => setCycle({ start: performance.now(), work: !cycle.work }), Math.max(0, remaining));
    return () => window.clearTimeout(timer);
  }, [both, cycle, settings.islandRotationSeconds]);

  const showingWork = Boolean(status?.work && (cycle.work || !status.pending));
  const group = showingWork ? status?.work : status?.pending ?? status?.fallback;
  const hosts = settings.islandShowAgentIcons
    ? (group?.hosts ?? []).filter((host) => settings.islandIconHosts.includes(host))
    : [];
  const label = t(group?.label || "待命中");
  const meta = group?.count != null ? t("{0} 项", group.count) : t(group?.meta || "⌄");
  const pendingDot = showingWork && Boolean(status?.pending);
  return (
    <div className="island-window" hidden={hidden} data-motion={settings.islandMotion}>
      <button type="button" className="island-collapsed" onClick={onExpand}
        aria-label={[t("展开灵动岛"), label, pendingDot && t("有待处理请求")].filter(Boolean).join("，")}>
        <span className="island-collapsed-status" key={label} data-motion={settings.islandMotion}>
          {hosts.length > 0 && (
            <span className="island-agent-icons">
              {hosts.map((host) => (
                <img key={host} alt={host === "generic" ? t("通用 Agent") : HOST_LABEL[host]} src={agentIcon(host)} width={16} height={16} />
              ))}
            </span>
          )}
          <span className="island-collapsed-label">
            {label}
            {pendingDot && <span className="island-pending-dot" aria-hidden="true" />}
          </span>
        </span>
        <span className="island-meta">{meta === "⌄" ? <ChevronDown className="island-chevron" /> : meta}</span>
      </button>
    </div>
  );
}

export function Island() {
  const { t, locale } = useTranslation();
  const { snapshot, error } = useSnapshot();
  const native = nativeMacWindows();
  const { settings } = useSettings();
  // Other platforms retain their existing inline expand/collapse controls.
  const showCollapseButton = !native || settings.islandDismissMode === "button";
  const [expanded, setExpanded] = useState(native);
  const [presentation, setPresentation] = useState(INITIAL_PRESENTATION);
  const menuHeader = native && presentation.headerHeight > 0;

  useEffect(() => {
    if (!native) return;
    let disposed = false;
    const receive = (next: IslandPresentation) => {
      if (!disposed) setPresentation((previous) => next.revision >= previous.revision ? next : previous);
    };
    const subscription = onIslandPresentation(receive);
    void subscription.catch(() => undefined).then(() => api.islandPresentation()).then(receive).catch(() => undefined);
    return () => {
      disposed = true;
      void subscription.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, [native]);
  const collapse = () => {
    setHandoff(null);
    if (native) void api.hideIsland().catch((error) => showToast(String(error)));
    else setExpanded(false);
  };
  const [busy, setBusy] = useState<string | null>(null);
  const [handoff, setHandoff] = useState<BoardHandoff | null>(null);
  useEffect(() => {
    if (native && !presentation.open) setHandoff(null);
  }, [native, presentation.open]);
  const [interactionDrafts, setInteractionDrafts] = useState<Record<string, SavedInteractionDraft>>({});
  const [legacyDrafts, setLegacyDrafts] = useState<Record<string, typeof EMPTY_LEGACY_DRAFT>>({});
  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    const receive = () => {
      if (disposed) return;
      void api.takeBoardHandoff().then((value) => {
        if (value && !disposed) setHandoff(value);
      }).catch(() => undefined);
    };
    const sub = listen("islet://board-handoff", receive);
    void sub.then(receive).catch(() => undefined);
    return () => { disposed = true; void sub.then((dispose) => dispose()).catch(() => undefined); };
  }, []);
  const [toast, setToast] = useState<string | null>(null);
  const [interactionBusy, setInteractionBusy] = useState(false);
  const panelRef = useRef<HTMLDivElement>(null);
  const toastTimer = useRef<number | undefined>(undefined);

  const active = snapshot.sessions[0];
  const isDemo = (session?: Session) => session?.host === "codex" && session.id === snapshot.demoSessionId;
  const displayText = (value: string | undefined, generated?: boolean, session?: Session) =>
    value && (generated || isDemo(session) ? t(value) : value);
  const hostName = (host: Session["host"]) => host === "generic" ? t("通用 Agent") : HOST_LABEL[host];
  const handoffKey = handoff ? requestKey(handoff.host, handoff.sessionId, handoff.id, handoff.createdAt) : "";
  const sessionPromptKey = (session: Session) => session.pending
    ? requestKey(session.host, session.id, session.pending.eventId, session.pending.createdAt) : "";
  const interactionKey = (request: Interaction) => requestKey(request.host, request.sessionId, request.id, request.createdAt);
  const handoffSession = handoff && !handoff.structured && snapshot.sessions.find((session) =>
    !session.ended && sessionPromptKey(session) === handoffKey);
  const pendingSession = handoffSession || snapshot.sessions.find((session) => !session.ended && session.pending);
  const pending = pendingSession?.pending;
  const replyable = !!pending && !!snapshot.replyablePrompts?.includes(pending.eventId);
  const queuedInteractions = pendingInteractions(snapshot.interactions);
  const pendingInteraction = queuedInteractions.find((request) => handoff?.structured &&
    interactionKey(request) === handoffKey) ?? (handoffSession ? undefined : queuedInteractions[0]);
  const activeInteractionKey = pendingInteraction ? interactionKey(pendingInteraction) : "";
  const activePromptKey = pendingSession ? sessionPromptKey(pendingSession) : "";
  const { other, multi, board } = legacyDrafts[activePromptKey] ?? EMPTY_LEGACY_DRAFT;
  const changeLegacy = (update: (draft: typeof EMPTY_LEGACY_DRAFT) => typeof EMPTY_LEGACY_DRAFT) =>
    setLegacyDrafts((current) => ({ ...current, [activePromptKey]: update(current[activePromptKey] ?? EMPTY_LEGACY_DRAFT) }));
  useEffect(() => {
    const keep = <T,>(current: Record<string, T>, keys: Set<string>) => {
      const entries = Object.entries(current).filter(([key]) => keys.has(key));
      return entries.length === Object.keys(current).length ? current : Object.fromEntries(entries);
    };
    setInteractionDrafts((current) => keep(current, new Set(queuedInteractions.map(interactionKey))));
    setLegacyDrafts((current) => keep(current, new Set(snapshot.sessions.filter((s) => !s.ended).map(sessionPromptKey))));
  }, [snapshot]);
  const resolvedInteraction = latestResolvedInteraction(snapshot.interactions);
  const interactionSession = (interaction?: Interaction) =>
    interaction
      ? snapshot.sessions.find(
          (session) =>
            session.host === interaction.host && session.id === interaction.sessionId,
        )
      : undefined;
  const pendingInteractionSession = interactionSession(pendingInteraction);
  const headerSession = pendingInteraction ? pendingInteractionSession : pendingSession ?? active;
  const focusedHost = pendingInteraction ? pendingInteraction.host : headerSession?.host;
  const orb = pendingInteraction ? "waiting" : statusClass(headerSession);

  const showToast = (text: string) => {
    setToast(text);
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 2800);
  };

  const handingOffLegacy = !!handoffSession;
  useEffect(() => {
    if (!handingOffLegacy || !handoff) return;
    const incoming = handoff.selections[0]?.selected ?? [];
    if (incoming.length) changeLegacy((draft) => !draft.other && !draft.multi.length && pending?.multiSelect
      ? { ...draft, multi: incoming } : { ...draft, board: incoming });
    const frame = requestAnimationFrame(() => {
      const input = panelRef.current?.querySelector<HTMLInputElement>(".prompt-other input");
      input?.scrollIntoView({ block: "nearest" });
      input?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [handoff, handingOffLegacy]);

  useEffect(() => {
    if (!expanded) {
      void api.islandSize(180, 40).catch(() => undefined);
      return;
    }
    const el = panelRef.current;
    if (!el) return;
    const header = el.querySelector(".island-header");
    const footer = el.querySelector(".island-footer");
    const content = el.querySelector(".island-body-content");
    if (!header || !footer || !content) return;
    let lastHeight = 0;
    const apply = () => {
      const height = native
        ? [header, content, footer].reduce((total, section) => total + section.getBoundingClientRect().height, 0)
        : el.offsetHeight + 12;
      const desiredHeight = Math.max(140, Math.ceil(height));
      if (desiredHeight !== lastHeight) {
        lastHeight = desiredHeight;
        void api.islandSize(400, desiredHeight).catch(() => undefined);
      }
    };
    apply();
    const ro = new ResizeObserver(apply);
    if (native) {
      [header, content, footer].forEach((section) => ro.observe(section));
    } else {
      ro.observe(el);
    }
    return () => ro.disconnect();
  }, [expanded, native]);

  useEffect(() => {
    if (!native && expanded && snapshot.unread > 0) {
      void api.markRead().catch(() => undefined);
    }
  }, [expanded, native, snapshot.unread]);

  const expand = () => {
    setExpanded(true);
  };

  const answer = async (prompt: PendingPrompt, value: unknown) => {
    setBusy(prompt.eventId);
    try {
      if (!await api.answer(prompt.eventId, value)) throw new Error(t("这项请求已结束或无法回传"));
      changeLegacy(() => EMPTY_LEGACY_DRAFT);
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
      changeLegacy((draft) => ({ ...draft, multi: draft.multi.includes(label)
        ? draft.multi.filter((item) => item !== label) : [...draft.multi, label] }));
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

  const collapseText = pendingInteraction || pending ? t("待处理") : active ? t(STATUS_LABEL[active.status]) : t("待命中");

  const progress = active ? progressText(active) : null;
  const showIndeterminate = active?.status === "working" && active.progress == null;

  return (
    <>
      {!native && <CollapsedIsland status={snapshot.islandStatus} hidden={expanded} onExpand={expand} />}
      <div className={native ? "island-window native-island" : "island-window"}
        hidden={!expanded}
        data-motion={native ? presentation.motion : undefined}
        data-attached={native && presentation.attached ? "true" : undefined}>
        <div className="island-panel" ref={panelRef}>
          {menuHeader && (
            <div className="island-menu-header" style={{
              height: presentation.headerHeight,
              gridTemplateColumns: [presentation.cameraLeft + "px", (presentation.cameraRight - presentation.cameraLeft) + "px", "minmax(0, 1fr)"].join(" "),
            }}>
              <span className="island-menu-status" title={displayText(headerSession?.title, false, headerSession)}>
                {focusedHost ? hostName(focusedHost) : collapseText}
              </span>
              <span aria-hidden="true" />
            </div>
          )}
          <div className="island-header">
            <span className={`status-orb ${orb}`} />
            <div className="island-header-main">
              <div className="island-header-title">
                {headerSession
                  ? displayText(headerSession.title, false, headerSession) || displayText(headerSession.activity, headerSession.activityGenerated, headerSession) || t("AI 会话")
                  : "Islet Pet"}
              </div>
              <div className="island-header-sub">
                {headerSession ? (
                  <>
                    <span className="host-chip">{hostName(headerSession.host)}</span>
                    <span>{SURFACE_LABEL[headerSession.surface] ?? headerSession.surface}</span>
                    <span>·</span>
                    <span>{t(STATUS_LABEL[headerSession.status])}</span>
                  </>
                ) : (
                  <span>{pendingInteraction ? t("待处理") : t("灵动岛与桌宠")}</span>
                )}
              </div>
            </div>
            {!native && <button type="button" className="icon-btn" onClick={collapse} aria-label={t("收起")}>
              <ChevronUp />
            </button>}
          </div>

          <div className="island-body">
            <div className="island-body-content">
              {pendingInteraction ? (
                <InteractionCard
                  key={activeInteractionKey}
                  interaction={pendingInteraction}
                  handoff={handoff?.structured && handoffKey === activeInteractionKey ? handoff : null}
                  savedDraft={interactionDrafts[activeInteractionKey]}
                  onDraftChange={(draft) => setInteractionDrafts((current) => ({ ...current, [activeInteractionKey]: draft }))}
                  session={pendingInteractionSession}
                  queueCount={queuedInteractions.length - 1}
                  busy={interactionBusy}
                  onSubmit={(answer) => void answerInteraction(answer)}
                  onError={showToast}
                />
              ) : pending ? (
                <div className="prompt-card" role="alertdialog" aria-label={displayText(pending.title, pending.titleGenerated, pendingSession)}>
                  <div className="prompt-eyebrow">
                    {pending.kind === "question.requested" ? <ChatIcon /> : <ShieldIcon />}
                    {pending.kind === "question.requested" ? t("需要你的回答") : t("请求你的授权")}
                  </div>
                  <div className="prompt-question">{displayText(pending.question, pending.questionGenerated, pendingSession)}</div>
                  {!replyable && (
                    <div className="prompt-options">
                      {pending.kind === "question.requested" && pending.options.map((option, index) => (
                        <div key={index} className="prompt-option">
                          <span className="prompt-option-label">{displayText(option.label, pending.optionsGenerated, pendingSession)}</span>
                          {option.description && <span className="prompt-option-desc">{displayText(option.description, false, pendingSession)}</span>}
                        </div>
                      ))}
                      <button type="button" className="ghost-btn primary"
                        onClick={() => void api.openPromptSource(pending.eventId).catch((error) => showToast(String(error)))}>
                        {t("打开{0}", pendingSession?.host && pendingSession.host !== "generic" ? HOST_LABEL[pendingSession.host] : t("来源应用"))}
                      </button>
                    </div>
                  )}
                  {replyable && <>
                  {board.length > 0 && <div className="interaction-note">
                    <p>{t("板端选择：")}{board.join("、")}</p>
                    <button type="button" className="ghost-btn" onClick={() => changeLegacy((draft) => ({ ...draft, board: [] }))}>{t("保留电脑草稿")}</button>
                    {pending.multiSelect && <button type="button" className="ghost-btn"
                      onClick={() => changeLegacy((draft) => ({ other: "", multi: draft.board, board: [] }))}>{t("采用板端选择")}</button>}
                  </div>}
                  <div className="prompt-options">
                    {pending.options.map((option, index) => {
                      const selected = multi.includes(option.label);
                      return (
                        <button
                          key={`${displayText(option.label, pending.optionsGenerated, pendingSession)}-${index}`}
                          type="button"
                          className="prompt-option"
                          style={selected ? { borderColor: "var(--accent)", background: "rgba(130,170,255,.1)" } : undefined}
                          disabled={busy === pending.eventId}
                          onClick={() => choose(pending, option.label, option.value)}
                        >
                          <span className="prompt-option-label">
                            <span className="prompt-option-key">{index + 1}</span>
                            {displayText(option.label, pending.optionsGenerated, pendingSession)}
                          </span>
                          {option.description && (
                            <span className="prompt-option-desc">{displayText(option.description, false, pendingSession)}</span>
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
                        {t("提交选择（{0}）", multi.length)}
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
                        onChange={(event) => {
                          const text = event.target.value;
                          changeLegacy((draft) => ({ ...draft, other: text }));
                        }}
                        placeholder={t("或者输入其他回答…")}
                        maxLength={300}
                        aria-label={t("其他回答")}
                      />
                      <button type="submit" disabled={!other.trim() || busy === pending.eventId}>
                        {t("发送")}</button>
                    </form>
                  )}
                  </>}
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
                        ? t("正在进行")
                        : active.status === "failed"
                          ? t("任务失败")
                          : active.status === "idle"
                            ? t("已就绪")
                            : t(STATUS_LABEL[active.status])}
                    </span>
                    {progress && <span className="state-time">{progress}</span>}
                    {!progress && <span className="state-time">{fmtTime(active.lastEventAt, locale)}</span>}
                  </div>
                  <div className="state-message">
                    {displayText(active.activity, active.activityGenerated, active) || displayText(active.message, active.messageGenerated, active) || displayText(active.title, false, active) || t("等待下一步指令")}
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
                  <div className="empty-title">{error ? t("暂时连接不到本地服务") : t("暂无进行中的任务")}</div>
                  <div className="empty-sub">
                    {error
                      ? t("请从桌面应用中打开这个窗口。")
                      : t("没有 AI 在忙。可以先去「设置 → 接入」勾选宿主，或者用下面的演示看看灵动岛的样子。")}
                  </div>
                  <div className="demo-row">
                    {(
                      [
                        [t("开始任务"), "prompt"],
                        [t("提问"), "question"],
                        [t("授权"), "permission"],
                        [t("完成"), "complete"],
                        [t("失败"), "fail"],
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
                    <span className="timeline-title">{t("最近动态")}</span>
                    <span className="timeline-count">{t("{0} 条", snapshot.recent.length)}</span>
                  </div>
                  {snapshot.recent
                    .slice(-4)
                    .reverse()
                    .map((item) => (
                      <div className="timeline-row" key={item.id}>
                        <span className={`timeline-dot ${timelineClass(item)}`} />
                        <span className="timeline-text">{item.textGenerated || (item.host === "codex" && item.sessionId === snapshot.demoSessionId) ? t(item.text) : item.text}</span>
                        <span className="timeline-time">{fmtTime(item.ts, locale)}</span>
                      </div>
                    ))}
                </div>
              )}
            </div>
          </div>

          <div className="island-footer">
            <button
              type="button"
              className="ghost-btn"
              onClick={() => void api.openSettings().catch((e) => showToast(String(e)))}
            >
              <SettingsIcon />
              {t("设置")}</button>
            {active && active.id === snapshot.demoSessionId && active.host === "codex" && (
              <button
                type="button"
                className="ghost-btn"
                onClick={() => void api.demo("progress").catch((e) => showToast(String(e)))}
              >
                <SparkleIcon />
                {t("演示推进")}</button>
            )}
            <span className="footer-spacer" />
            {showCollapseButton && <button
              type="button"
              className="ghost-btn primary"
              onClick={collapse}
            >
              {t("收起")}</button>}
          </div>
        </div>
        {toast && <div className="toast error">{translateDiagnostic(t, toast)}</div>}
      </div>
    </>
  );
}
