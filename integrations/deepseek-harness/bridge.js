import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";

export const PROTOCOL_VERSION = 1;
export const HOST = "dsh";
export const MAX_EVENT_QUEUE = 64;
export const DEFAULT_WAIT_MS = 20_000;
export const DEFAULT_SUBMIT_TIMEOUT_MS = 1_500;
export const DEFAULT_LOOKUP_TIMEOUT_MS = 700;
export const DEFAULT_CANCEL_TIMEOUT_MS = 500;
export const DEFAULT_ACK_TIMEOUT_MS = 500;
export const DEFAULT_EVENT_TIMEOUT_MS = 800;

const CONTROL_CHARS = /[\u0000-\u001f\u007f-\u009f]/;
const CONTROL_CHARS_GLOBAL = /[\u0000-\u001f\u007f-\u009f]/g;
const TOOL_NAME_LIMIT = 80;
const TOOL_NAME_CACHE_LIMIT = 512;

function charLength(value) {
  return [...value].length;
}

function truncateChars(value, limit) {
  const chars = [...value];
  return chars.length > limit ? chars.slice(0, limit).join("") : value;
}

function cleanText(value, limit) {
  if (typeof value !== "string") return undefined;
  const text = value.trim();
  if (!text) return undefined;
  return truncateChars(text, limit);
}

function displayToolName(value) {
  if (typeof value !== "string") return "";
  const text = value.replace(CONTROL_CHARS_GLOBAL, " ").trim();
  if (!text) return "";
  return truncateChars(text, TOOL_NAME_LIMIT);
}

function agentIdOf(agent) {
  if (typeof agent?.id === "string" && agent.id) return agent.id;
  if (typeof agent?.session?.id === "string" && agent.session.id) return agent.session.id;
  return null;
}

function sessionIdOf(session) {
  if (typeof session?.id === "string" && session.id) return session.id;
  return null;
}

function sessionSeqOf(session) {
  return Number.isSafeInteger(session?.seq) && session.seq >= 0 ? session.seq : null;
}

function normalizedTimestamp(value) {
  if (typeof value === "number" && Number.isFinite(value)) {
    return value < 1_000_000_000_000 ? Math.trunc(value * 1_000) : Math.trunc(value);
  }
  return Date.now();
}

/** Runtime directory used by the desktop app; tests can point this at a temporary directory. */
export function runtimePath(env = process.env) {
  const home =
    typeof env?.ISLET_PET_HOME === "string" && env.ISLET_PET_HOME.trim()
      ? env.ISLET_PET_HOME
      : join(homedir(), ".islet-pet");
  return join(home, "runtime", "ingress.json");
}

/**
 * Link optional abort signals without relying on AbortSignal.any, so the
 * plugin runs on every Node version supported by the harness.
 */
export function linkSignals(signals) {
  const controller = new AbortController();
  const attached = [];
  const onAbort = () => controller.abort();
  for (const signal of signals) {
    if (!signal) continue;
    if (signal.aborted) {
      controller.abort();
      break;
    }
    signal.addEventListener("abort", onAbort, { once: true });
    attached.push(signal);
  }
  return {
    signal: controller.signal,
    dispose() {
      for (const signal of attached) signal.removeEventListener("abort", onAbort);
      attached.length = 0;
    },
  };
}

function runtimeIsUsable(value) {
  return (
    value !== null &&
    typeof value === "object" &&
    value.protocol === PROTOCOL_VERSION &&
    Number.isInteger(value.port) &&
    value.port > 0 &&
    value.port <= 65_535 &&
    typeof value.token === "string" &&
    value.token.length > 0 &&
    value.token.length <= 4_096 &&
    !CONTROL_CHARS.test(value.token) &&
    !/\s/.test(value.token)
  );
}

function sameInteraction(request, interaction) {
  if (
    !interaction ||
    typeof interaction !== "object" ||
    interaction.id !== request.id ||
    interaction.host !== request.host ||
    interaction.sessionId !== request.sessionId ||
    interaction.kind !== request.kind
  ) {
    return false;
  }
  if (request.kind === "permission") {
    return (
      typeof interaction.permission === "object" &&
      interaction.permission?.toolName === request.permission.toolName
    );
  }
  if (!Array.isArray(interaction.questions) || interaction.questions.length !== request.questions.length) {
    return false;
  }
  return request.questions.every(
    (question, index) =>
      interaction.questions[index]?.id === question.id &&
      interaction.questions[index]?.question === question.question &&
      interaction.questions[index]?.multiSelect === question.multiSelect,
  );
}

/** Minimal HTTP client for the desktop app's authenticated loopback ingress. */
export class IsletPetClient {
  constructor(options = {}) {
    this.env = options.env ?? process.env;
    this.fetchImpl = options.fetchImpl ?? globalThis.fetch;
    this.waitMs = Math.min(25_000, Math.max(0, options.waitMs ?? DEFAULT_WAIT_MS));
    this.submitTimeoutMs = options.submitTimeoutMs ?? DEFAULT_SUBMIT_TIMEOUT_MS;
    this.lookupTimeoutMs = options.lookupTimeoutMs ?? DEFAULT_LOOKUP_TIMEOUT_MS;
    this.cancelTimeoutMs = options.cancelTimeoutMs ?? DEFAULT_CANCEL_TIMEOUT_MS;
    this.ackTimeoutMs = options.ackTimeoutMs ?? DEFAULT_ACK_TIMEOUT_MS;
    this.eventTimeoutMs = options.eventTimeoutMs ?? DEFAULT_EVENT_TIMEOUT_MS;
    this.waitTimeoutSlackMs = options.waitTimeoutSlackMs ?? 1_500;
  }

  async _loadRuntime() {
    const text = await readFile(runtimePath(this.env), "utf8");
    const value = JSON.parse(text);
    if (!runtimeIsUsable(value)) throw new Error("ingress runtime is not usable");
    return {
      baseUrl: `http://127.0.0.1:${value.port}`,
      token: value.token,
    };
  }

  async _request(method, path, body, options = {}) {
    const { signal, timeoutMs } = options;
    if (signal?.aborted) return { kind: "aborted" };
    let runtime;
    try {
      runtime = await this._loadRuntime();
    } catch {
      return { kind: "unavailable" };
    }
    if (signal?.aborted) return { kind: "aborted" };

    const controller = new AbortController();
    let timedOut = false;
    const timer = setTimeout(() => {
      timedOut = true;
      controller.abort();
    }, timeoutMs);
    const onAbort = () => controller.abort();
    signal?.addEventListener("abort", onAbort, { once: true });
    try {
      const headers = { authorization: `Bearer ${runtime.token}` };
      let payload;
      if (body !== undefined) {
        headers["content-type"] = "application/json";
        payload = JSON.stringify(body);
      }
      const response = await this.fetchImpl(`${runtime.baseUrl}${path}`, {
        method,
        headers,
        body: payload,
        signal: controller.signal,
        redirect: "error",
      });
      let data = null;
      try {
        data = await response.json();
      } catch {
        // A malformed or empty body is handled by the caller's status checks.
      }
      return { kind: "response", status: response.status, data };
    } catch (error) {
      return {
        kind: timedOut ? "timeout" : signal?.aborted ? "aborted" : "network",
        error,
      };
    } finally {
      clearTimeout(timer);
      signal?.removeEventListener("abort", onAbort);
    }
  }

  async _lookup(request) {
    const result = await this._request(
      "GET",
      `/v1/interactions/${encodeURIComponent(request.id)}`,
      undefined,
      { timeoutMs: this.lookupTimeoutMs },
    );
    return (
      result.kind === "response" &&
      result.status === 200 &&
      result.data?.ok === true &&
      sameInteraction(request, result.data.interaction)
    );
  }

  /**
   * Submit a newly generated interaction id. A timeout is ambiguous: check
   * whether the app accepted the id before allowing the caller to delegate.
   * The app responds 202 for a new id and 200 when an identical id already
   * exists; both confirm ownership.
   */
  async submitInteraction(request, options = {}) {
    const result = await this._request("POST", "/v1/interactions", request, {
      timeoutMs: this.submitTimeoutMs,
      signal: options.signal,
    });
    if (result.kind === "response") {
      return {
        accepted:
          (result.status === 200 || result.status === 202) &&
          result.data?.ok === true &&
          result.data?.interaction?.id === request.id,
      };
    }
    if (result.kind === "aborted") {
      return { accepted: await this._lookup(request) };
    }
    // Timeout or network failure after dispatch: the request may have landed.
    return { accepted: await this._lookup(request) };
  }

  async waitForDecision(id, options = {}) {
    const { signal } = options;
    const query = `?waitMs=${encodeURIComponent(String(this.waitMs))}`;
    for (;;) {
      if (signal?.aborted) return { kind: "aborted" };
      const result = await this._request(
        "GET",
        `/v1/interactions/${encodeURIComponent(id)}/wait${query}`,
        undefined,
        {
          timeoutMs: this.waitMs + this.waitTimeoutSlackMs,
          signal,
        },
      );
      if (signal?.aborted || result.kind === "aborted") return { kind: "aborted" };
      if (result.kind !== "response") return { kind: "unavailable" };
      if (result.status === 404) return { kind: "expired" };
      if (result.status !== 200 || result.data?.ok !== true || result.data?.id !== id) {
        return { kind: "unavailable" };
      }
      switch (result.data.status) {
        case "pending":
          continue;
        case "answered":
          return { kind: "answered", answer: result.data.answer };
        case "cancelled":
          return { kind: "cancelled" };
        case "expired":
          return { kind: "expired" };
        case "failed":
          return { kind: "failed" };
        case "confirmed":
          return { kind: "confirmed" };
        default:
          return { kind: "unavailable" };
      }
    }
  }

  async acknowledge(id, delivered) {
    return this._request(
      "POST",
      `/v1/interactions/${encodeURIComponent(id)}/ack`,
      { delivered },
      { timeoutMs: this.ackTimeoutMs },
    );
  }

  async cancel(id) {
    return this._request(
      "POST",
      `/v1/interactions/${encodeURIComponent(id)}/cancel`,
      undefined,
      { timeoutMs: this.cancelTimeoutMs },
    );
  }

  async submitEvent(event) {
    return this._request("POST", "/v1/events", event, {
      timeoutMs: this.eventTimeoutMs,
    });
  }
}

/**
 * Bounded, best-effort status event queue. Presentation events may be dropped
 * when Islet Pet is unavailable; questions and approvals never use this path.
 */
export class EventQueue {
  constructor(options) {
    this.sender = options.sender;
    this.maxSize = options.maxSize ?? MAX_EVENT_QUEUE;
    this.items = [];
    this.draining = false;
    this.disposed = false;
  }

  push(event) {
    if (this.disposed) return;
    this.items.push(event);
    while (this.items.length > this.maxSize) this.items.shift();
    void this._drain();
  }

  async _drain() {
    if (this.draining) return;
    this.draining = true;
    try {
      while (!this.disposed && this.items.length > 0) {
        const event = this.items.shift();
        try {
          await this.sender(event);
        } catch {
          // Status events are best effort and must never affect a host turn.
        }
      }
    } finally {
      this.draining = false;
    }
    if (!this.disposed && this.items.length > 0) void this._drain();
  }

  dispose() {
    this.disposed = true;
    this.items.length = 0;
  }
}

export function buildPermissionBody(request) {
  if (!request || typeof request.toolName !== "string") return null;
  const toolName = request.toolName.trim();
  if (!toolName || charLength(toolName) > 160 || CONTROL_CHARS.test(toolName)) return null;
  const display = request.displayReason;
  let reason;
  if (display && typeof display === "object") {
    for (const key of ["zh", "zh-CN", "zh_CN", "en"]) {
      if (typeof display[key] === "string" && display[key].trim()) {
        reason = display[key];
        break;
      }
    }
  }
  if (reason === undefined) reason = request.reason;
  const permission = { toolName };
  const cleanReason = cleanText(reason, 1_000);
  if (cleanReason) permission.reason = cleanReason;
  return { kind: "permission", permission };
}

export function buildQuestionBody(questions) {
  if (!Array.isArray(questions) || questions.length < 1 || questions.length > 16) return null;
  const ids = new Set();
  const result = [];
  for (const question of questions) {
    if (!question || typeof question !== "object") return null;
    if (question.intent !== undefined) return null;
    if (
      typeof question.id !== "string" ||
      !question.id.trim() ||
      charLength(question.id) > 128 ||
      CONTROL_CHARS.test(question.id) ||
      ids.has(question.id)
    ) {
      return null;
    }
    ids.add(question.id);
    if (
      typeof question.question !== "string" ||
      !question.question.trim() ||
      charLength(question.question) > 2_000
    ) {
      return null;
    }
    let header;
    if (question.header !== undefined) {
      if (typeof question.header !== "string") return null;
      header = question.header.trim();
      if (charLength(header) > 120) return null;
    }
    let detail;
    if (question.detail !== undefined) {
      if (typeof question.detail !== "string") return null;
      detail = question.detail.trim();
      if (charLength(detail) > 12_000) return null;
    }
    if (question.options !== undefined && !Array.isArray(question.options)) return null;
    const options = question.options ?? [];
    if (options.length > 16) return null;
    const labels = new Set();
    const cleanOptions = [];
    for (const option of options) {
      if (!option || typeof option !== "object") return null;
      if (
        typeof option.label !== "string" ||
        !option.label.trim() ||
        charLength(option.label) > 160 ||
        labels.has(option.label)
      ) {
        return null;
      }
      labels.add(option.label);
      const clean = { label: option.label };
      if (option.description !== undefined) {
        if (typeof option.description !== "string") return null;
        const description = option.description.trim();
        if (charLength(description) > 800) return null;
        if (description) clean.description = description;
      }
      cleanOptions.push(clean);
    }
    const cleanQuestion = {
      id: question.id,
      question: question.question,
      options: cleanOptions,
      multiSelect: question.multiSelect === true,
      allowOther: true,
    };
    if (header) cleanQuestion.header = header;
    if (detail) cleanQuestion.detail = detail;
    result.push(cleanQuestion);
  }
  return { kind: "question", questions: result };
}

export function mapPermissionDecision(answer) {
  if (!answer || typeof answer !== "object") return null;
  if (answer.answers !== undefined && (!Array.isArray(answer.answers) || answer.answers.length > 0)) {
    return null;
  }
  if (answer.decision === "allow-once") return "allow-once";
  if (answer.decision === "reject") return "reject";
  return null;
}

/**
 * Convert the app's answer back into the host's exact question ids and option
 * labels. Invalid, partial, duplicated, or mismatched data is never repaired.
 */
export function mapQuestionAnswers(questions, answer) {
  if (!answer || typeof answer !== "object" || !Array.isArray(answer.answers ?? [])) return null;
  const items = answer.answers ?? [];
  if (items.length !== questions.length) return null;
  const byId = new Map();
  for (const item of items) {
    if (!item || typeof item !== "object" || typeof item.id !== "string" || byId.has(item.id)) {
      return null;
    }
    byId.set(item.id, item);
  }
  const mapped = [];
  for (const question of questions) {
    const item = byId.get(question.id);
    if (!item) return null;
    if (item.selected !== undefined && !Array.isArray(item.selected)) return null;
    const selected = item.selected ?? [];
    const allowed = new Set(question.options.map((option) => option.label));
    const seen = new Set();
    for (const label of selected) {
      if (typeof label !== "string" || !allowed.has(label) || seen.has(label)) return null;
      seen.add(label);
    }
    if (!question.multiSelect && selected.length > 1) return null;
    let custom;
    if (item.custom !== undefined && item.custom !== null) {
      if (typeof item.custom !== "string") return null;
      const trimmed = item.custom.trim();
      if (charLength(trimmed) > 4_000) return null;
      if (trimmed) custom = trimmed;
    }
    if (!question.allowOther && custom !== undefined) return null;
    if (!question.multiSelect && custom !== undefined && selected.length > 0) return null;
    mapped.push({
      id: question.id,
      selected: [...selected],
      ...(custom === undefined ? {} : { custom }),
    });
  }
  return { answers: mapped };
}

function makeEvent(id, sessionId, kind, ts, payload, cwd) {
  return {
    v: 1,
    id,
    ts,
    host: HOST,
    surface: "desktop",
    sessionId,
    ...(cwd ? { cwd } : {}),
    kind,
    payload,
  };
}

/** Map one committed host session event to a content-free Islet Pet status event. */
export function mapSessionEvent(session, event, options = {}) {
  const sessionId = sessionIdOf(session);
  const seq = Number.isSafeInteger(event?.seq) && event.seq >= 0 ? event.seq : null;
  if (!sessionId || seq === null) return [];
  const ts = normalizedTimestamp(event.time);
  const data = event.data;
  const emit = (kind, payload = {}) =>
    makeEvent(`dsh:${sessionId}:${seq}:${kind}`, sessionId, kind, ts, payload);

  switch (event.type) {
    case "user/message":
      if (data?.source?.kind !== "user") return [];
      return [emit("prompt.submitted")];
    case "turn/start":
      return [emit("activity.started", { label: "开始处理" })];
    case "tool/call": {
      const name = displayToolName(data?.name);
      return [emit("activity.started", { label: name ? `使用工具 ${name}` : "正在处理" })];
    }
    case "tool/result": {
      const name = displayToolName(options.toolName);
      const label = data?.message?.isError ? "工具调用失败" : "工具调用完成";
      return [emit("activity.finished", { label: name ? `${label}：${name}` : label })];
    }
    case "turn/end": {
      const reason = data?.reason?.kind;
      switch (reason) {
        case "completed":
          return [emit("turn.completed")];
        case "error":
          return [emit("turn.failed", { message: "DeepSeek Harness 报告本轮失败" })];
        case "blocked":
          return [emit("turn.failed", { message: "DeepSeek Harness 报告本轮被阻止，未完成" })];
        case "max-tokens":
          return [emit("turn.failed", { message: "本轮达到输出长度上限，尚未完成" })];
        case "aborted":
          return [emit("turn.cancelled", { message: "本轮已中止" })];
        case "interrupted":
          return [emit("turn.cancelled", { message: "本轮已中断" })];
        case "forked":
          return [];
        default:
          return [emit("turn.cancelled", { message: "本轮已结束" })];
      }
    }
    default:
      return [];
  }
}

function sessionStartedEvent(session, agent) {
  const sessionId = sessionIdOf(session) ?? agentIdOf(agent);
  if (!sessionId) return null;
  const seq = sessionSeqOf(session) ?? 0;
  const cwd =
    typeof session?.header?.cwd === "string" && session.header.cwd ? session.header.cwd : undefined;
  return makeEvent(
    `dsh:${sessionId}:session.started:${seq}`,
    sessionId,
    "session.started",
    Date.now(),
    {},
    cwd,
  );
}

function sessionEndedEvent(session, agent) {
  const sessionId = sessionIdOf(session) ?? agentIdOf(agent);
  if (!sessionId) return null;
  const seq = sessionSeqOf(session) ?? 0;
  return makeEvent(
    `dsh:${sessionId}:session.ended:${seq}`,
    sessionId,
    "session.ended",
    Date.now(),
    {},
  );
}

function questionFailureMessage(outcome) {
  if (outcome === "aborted" || outcome === "cancelled") {
    return "请求已取消，没有提交回答。";
  }
  if (outcome === "expired") return "在 Islet Pet 中回答超时，没有提交回答。";
  if (outcome === "failed") {
    return "Islet Pet 报告这次回答未送达，没有提交给 DeepSeek Harness。";
  }
  return "Islet Pet 未提交回答，DeepSeek Harness 无法继续等待；请重试。";
}

/**
 * Protocol bridge without Cordis coupling. `index.js` supplies the listeners;
 * this class owns network calls, idempotent answer handling, bounded status
 * delivery, and cleanup of in-flight requests.
 */
export class Bridge {
  constructor(options = {}) {
    this.client =
      options.client ??
      new IsletPetClient({
        env: options.env,
        fetchImpl: options.fetchImpl,
        waitMs: options.waitMs,
        submitTimeoutMs: options.submitTimeoutMs,
        lookupTimeoutMs: options.lookupTimeoutMs,
        cancelTimeoutMs: options.cancelTimeoutMs,
        ackTimeoutMs: options.ackTimeoutMs,
        eventTimeoutMs: options.eventTimeoutMs,
        waitTimeoutSlackMs: options.waitTimeoutSlackMs,
      });
    this.queue = new EventQueue({
      sender: (event) => this.client.submitEvent(event),
      maxSize: options.maxEventQueue ?? MAX_EVENT_QUEUE,
    });
    this.lifecycle = new AbortController();
    this.pending = new Map();
    this.agentControllers = new Map();
    this.disposedAgents = new Set();
    this.toolNames = new Map();
    this.disposed = false;
  }

  _agentController(agentId) {
    let controller = this.agentControllers.get(agentId);
    if (!controller) {
      controller = new AbortController();
      this.agentControllers.set(agentId, controller);
    }
    return controller;
  }

  _isAborted(agentId, signal) {
    return Boolean(
      signal?.aborted ||
        this.lifecycle.signal.aborted ||
        this.disposedAgents.has(agentId) ||
        this.agentControllers.get(agentId)?.signal.aborted,
    );
  }

  _rememberToolName(key, name) {
    if (this.toolNames.size >= TOOL_NAME_CACHE_LIMIT && !this.toolNames.has(key)) {
      const oldest = this.toolNames.keys().next().value;
      if (oldest !== undefined) this.toolNames.delete(oldest);
    }
    this.toolNames.set(key, name);
  }

  onSessionEvent(session, event) {
    try {
      const sessionId = sessionIdOf(session) ?? agentIdOf(event?.agent);
      let toolName;
      if (event?.type === "tool/call") {
        const callId = event.data?.callId;
        const name = typeof event.data?.name === "string" ? event.data.name : "";
        if (sessionId && typeof callId === "string" && name) {
          this._rememberToolName(`${sessionId}:${callId}`, displayToolName(name));
        }
      } else if (event?.type === "tool/result") {
        const callId = event.data?.message?.toolCallId;
        if (sessionId && typeof callId === "string") {
          const key = `${sessionId}:${callId}`;
          toolName = this.toolNames.get(key);
          this.toolNames.delete(key);
        }
      }
      for (const mapped of mapSessionEvent(session, event, { toolName })) {
        this.queue.push(mapped);
      }
    } catch {
      // Observation is best effort and must never interfere with a session.
    }
  }

  onAgentCreated(payload) {
    try {
      const agent = payload?.agent;
      const session = agent?.session ?? payload?.session;
      const sessionId = sessionIdOf(session) ?? agentIdOf(agent);
      if (sessionId) {
        this.disposedAgents.delete(sessionId);
        // A resumed session may reuse its id; a fresh lifecycle gets a fresh controller.
        this.agentControllers.delete(sessionId);
      }
      const event = sessionStartedEvent(session, agent);
      if (event) this.queue.push(event);
    } catch {
      // `agent/created` is serial; throwing here would fail agent creation.
    }
  }

  onAgentDisposed(payload) {
    try {
      const agent = payload?.agent;
      const session = agent?.session;
      const sessionId = sessionIdOf(session) ?? agentIdOf(agent);
      if (!sessionId) return;
      this.disposedAgents.add(sessionId);
      const controller = this.agentControllers.get(sessionId);
      if (controller) {
        controller.abort();
        this.agentControllers.delete(sessionId);
      }
      for (const id of [...this.pending.keys()]) {
        if (this.pending.get(id)?.agentId === sessionId) void this._cancel(id);
      }
      for (const key of [...this.toolNames.keys()]) {
        if (key.startsWith(`${sessionId}:`)) this.toolNames.delete(key);
      }
      const event = sessionEndedEvent(session, agent);
      if (event) this.queue.push(event);
    } catch {
      // Disposal listeners are also contained by the host.
    }
  }

  async _cancel(id) {
    try {
      await this.client.cancel(id);
    } catch {
      // Cancellation is best effort; fail closed regardless.
    }
  }

  async _ack(id, delivered) {
    try {
      const result = await this.client.acknowledge(id, delivered);
      return result.kind === "response" && result.status === 200;
    } catch {
      return false;
    }
  }

  async _run(body, options) {
    const { agentId, signal } = options;
    const id = `islet-${randomUUID()}`;
    const request = { id, host: HOST, sessionId: agentId, ...body };
    const linked = linkSignals([
      signal,
      this.lifecycle.signal,
      this._agentController(agentId).signal,
    ]);
    if (linked.signal.aborted) {
      linked.dispose();
      return { admitted: false, outcome: "fallback" };
    }
    this.pending.set(id, { agentId });
    let admitted = false;
    try {
      const created = await this.client.submitInteraction(request, { signal: linked.signal });
      admitted = created.accepted;
      if (!admitted) return { admitted: false, outcome: "fallback" };
      if (linked.signal.aborted) {
        await this._cancel(id);
        return { admitted: true, id, outcome: "aborted" };
      }
      const result = await this.client.waitForDecision(id, { signal: linked.signal });
      if (result.kind === "aborted" || linked.signal.aborted) {
        await this._cancel(id);
        return { admitted: true, id, outcome: "aborted" };
      }
      switch (result.kind) {
        case "answered":
          if (linked.signal.aborted) {
            await this._cancel(id);
            return { admitted: true, id, outcome: "aborted" };
          }
          return { admitted: true, id, outcome: "answered", answer: result.answer };
        case "cancelled":
          return { admitted: true, id, outcome: "cancelled" };
        case "expired":
          return { admitted: true, id, outcome: "expired" };
        case "failed":
          return { admitted: true, id, outcome: "failed" };
        case "confirmed":
          return { admitted: true, id, outcome: "confirmed" };
        default:
          await this._cancel(id);
          return { admitted: true, id, outcome: "unavailable" };
      }
    } catch {
      if (admitted) {
        await this._cancel(id);
        return { admitted: true, id, outcome: "unavailable" };
      }
      return { admitted: false, outcome: "fallback" };
    } finally {
      this.pending.delete(id);
      linked.dispose();
    }
  }

  async handleApproval(request, next) {
    const agentId = agentIdOf(request?.agent);
    const body = buildPermissionBody(request);
    if (!agentId || !body) return next();
    let delegated = false;
    let admitted = false;
    const delegate = () => {
      delegated = true;
      return next();
    };
    try {
      const run = await this._run(body, { agentId, signal: request.signal });
      admitted = run.admitted;
      if (!run.admitted) return delegate();
      if (run.outcome !== "answered") {
        return run.outcome === "aborted" || run.outcome === "cancelled"
          ? "cancelled"
          : "unavailable";
      }
      const decision = mapPermissionDecision(run.answer);
      if (!decision) {
        await this._ack(run.id, false);
        return "unavailable";
      }
      if (this._isAborted(agentId, request.signal)) {
        await this._cancel(run.id);
        return "cancelled";
      }
      await this._ack(run.id, true);
      if (this._isAborted(agentId, request.signal)) return "cancelled";
      return decision === "allow-once" ? "allowed-once" : "rejected";
    } catch (error) {
      if (!admitted && !delegated) return delegate();
      if (admitted) return "unavailable";
      throw error;
    }
  }

  async handleUserQuestions(request, next) {
    if (
      !request ||
      request.wait !== undefined ||
      request.timeout !== undefined ||
      request.timeoutMs !== undefined
    ) {
      return next();
    }
    if (Array.isArray(request.questions) && request.questions.some((question) => question?.intent !== undefined)) {
      return next();
    }
    const agentId = agentIdOf(request.agent);
    const body = buildQuestionBody(request.questions);
    if (!agentId || !body) return next();
    let delegated = false;
    let admitted = false;
    const delegate = () => {
      delegated = true;
      return next();
    };
    try {
      const run = await this._run(body, { agentId, signal: request.signal });
      admitted = run.admitted;
      if (!run.admitted) return delegate();
      if (run.outcome !== "answered") throw new Error(questionFailureMessage(run.outcome));
      const mapped = mapQuestionAnswers(body.questions, run.answer);
      if (!mapped) {
        await this._ack(run.id, false);
        throw new Error("Islet Pet 返回的回答与问题不匹配，未提交给 DeepSeek Harness。");
      }
      if (this._isAborted(agentId, request.signal)) {
        await this._cancel(run.id);
        throw new Error("请求已取消，没有提交回答。");
      }
      await this._ack(run.id, true);
      if (this._isAborted(agentId, request.signal)) {
        throw new Error("请求已取消，没有提交回答。");
      }
      return mapped;
    } catch (error) {
      if (!admitted) {
        if (delegated) throw error;
        return delegate();
      }
      throw error instanceof Error ? error : new Error("Islet Pet 未提交回答。");
    }
  }

  dispose() {
    if (this.disposed) return;
    this.disposed = true;
    this.lifecycle.abort();
    this.queue.dispose();
    for (const controller of this.agentControllers.values()) controller.abort();
    const ids = [...this.pending.keys()];
    this.pending.clear();
    this.agentControllers.clear();
    this.disposedAgents.clear();
    this.toolNames.clear();
    for (const id of ids) void this._cancel(id);
  }
}
