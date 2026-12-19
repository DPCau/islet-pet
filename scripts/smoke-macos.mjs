import assert from "node:assert/strict";
import { execFile, spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { mkdir, mkdtemp, readdir, readFile, realpath, rm, stat, writeFile } from "node:fs/promises";
import { request as httpRequest } from "node:http";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { promisify } from "node:util";

const runFile = promisify(execFile);

async function runHook(shim, env, host, payload) {
  const run = runFile(shim, ["--host", host, "--islet-pet"], {
    env,
    timeout: 5000,
    killSignal: "SIGKILL",
    maxBuffer: 4096,
  });
  let inputError;
  run.child.stdin?.on("error", (error) => { inputError = error; });
  run.child.stdin?.end(JSON.stringify(payload));
  const output = await run.catch(({ code, signal }) => {
    throw new Error(`islet-hook 执行失败（${signal ?? code ?? "未知错误"}），请确认桌面程序旁已构建或打包 shim`);
  });
  if (inputError) throw new Error(`无法向 islet-hook 写入模拟事件（${inputError.code}）`);
  assert.ok(output.stdout.length === 0 && output.stderr.length === 0, "观测 hook 不应向宿主输出内容");
}

async function until(probe, message) {
  const deadline = performance.now() + 10_000;
  while (performance.now() < deadline) {
    const value = await probe();
    if (value) return value;
    await delay(75);
  }
  throw new Error(message);
}

function localRequest(port, token, path, body) {
  const payload = body === undefined ? undefined : JSON.stringify(body);
  return new Promise((done, fail) => {
    // Use a direct loopback socket: never send the test token through a proxy.
    const request = httpRequest({
      hostname: "127.0.0.1",
      port,
      path: `/v1/${path}`,
      agent: false,
      method: payload === undefined ? "GET" : "POST",
      headers: {
        ...(token && { Authorization: `Bearer ${token}` }),
        ...(payload !== undefined && { "Content-Type": "application/json", "Content-Length": Buffer.byteLength(payload) }),
      },
      signal: AbortSignal.timeout(12_000),
    }, (response) => {
      response.setEncoding("utf8");
      let text = "";
      response.on("data", (part) => { text += part; });
      response.on("error", fail);
      response.on("end", () => {
        try {
          done({ status: response.statusCode, body: JSON.parse(text) });
        } catch {
          fail(new Error(`本地入口 ${path} 返回的不是 JSON`));
        }
      });
    });
    request.on("error", fail);
    request.end(payload);
  });
}

async function interactiveSmoke({ shim, env, hosts, root, request }) {
  const pending = (session) => until(async () => {
    const snapshot = (await request("snapshot")).body;
    return snapshot.interactions.find((item) => item.sessionId === session && item.state === "pending");
  }, "未收到隔离交互请求");
  const answer = async (interaction, body) => {
    const result = await request(`interactions/${interaction.id}/answer`, { body });
    assert.equal(result.status, 200);
  };
  const command = (host) => ({ type: "command", command: shim + " --interact --host " + host + " --islet-pet" });
  const configure = async (host, file, events) => {
    const config = join(hosts, file);
    await mkdir(dirname(config), { recursive: true });
    const hooks = Object.fromEntries(events.map((event) => [event, [{ hooks: [command(host)] }]]));
    await writeFile(config, JSON.stringify({ hooks }));
    return config;
  };
  const invoke = (host, session, input) => {
    const child = runFile(shim, ["--interact", "--host", host, "--islet-pet"], { env, timeout: 12_000 });
    child.child.stdin.end(JSON.stringify({ session_id: session, ...input }));
    return child.then(({ stdout }) => JSON.parse(stdout));
  };
  const approval = { hook_event_name: "PermissionRequest", tool_name: "Read", tool_input: { file_path: "sensitive-path" } };
  const config = await configure("codex", ".codex/hooks.json", ["PermissionRequest"]);
  const allow = invoke("codex", "permission", approval);
  const permission = await pending("permission");
  assert.ok(!JSON.stringify(permission).includes("sensitive-path"));
  assert.equal((await request(`interactions/${permission.id}/answer`, { body: { decision: "allow" } })).status, 422);
  await answer(permission, { decision: "allow-once" });
  assert.deepEqual((await allow).hookSpecificOutput, { hookEventName: "PermissionRequest", decision: { behavior: "allow" } });
  assert.equal((await request(`interactions/${permission.id}`)).body.interaction.state, "confirmed");
  const revoke = invoke("codex", "revoke", approval);
  const revoked = await pending("revoke");
  await writeFile(config, "{}");
  await answer(revoked, { decision: "allow-once" });
  assert.equal((await revoke).hookSpecificOutput.decision.behavior, "deny");
  const question = { hook_event_name: "PreToolUse", tool_name: "AskUserQuestion", tool_input: { questions: [
    { question: "哪几项？", options: [{ label: "甲" }, { label: "乙" }], multiSelect: true },
    { question: "原因？", options: [{ label: "默认" }], multiSelect: false },
  ] } };
  for (const [host, file] of [["claude_code", ".claude/settings.json"], ["workbuddy_cli", ".codebuddy/settings.json"], ["workbuddy", ".workbuddy/settings.json"]]) {
    await configure(host, file, ["PermissionRequest", "PreToolUse"]);
    const reply = invoke(host, host, question);
    const item = await pending(host);
    assert.equal(item.questions.length, 2);
    await answer(item, { answers: [{ id: "q1", custom: "手写内容" }, { id: "q0", selected: ["乙", "甲"] }] });
    assert.deepEqual((await reply).hookSpecificOutput.updatedInput, { ...question.tool_input, answers: { "哪几项？": "乙,甲", "原因？": "手写内容" } });
    const denied = invoke(host, host, approval);
    await answer(await pending(host), { decision: "reject" });
    assert.equal((await denied).hookSpecificOutput.decision.behavior, "deny");
  }
  await configure("gemini", ".gemini/settings.json", ["BeforeTool"]);
  const gate = invoke("gemini", "gate", { hook_event_name: "BeforeTool", tool_name: "read_file" });
  const gated = await pending("gate");
  await request(`interactions/${gated.id}/cancel`, { body: {} });
  assert.equal((await gate).decision, "deny");

  // A mock app-server echoes client frames. Responses therefore traverse both
  // pipes, including the path which bypasses Islet for secret input requests.
  const mock = join(root, "codex");
  await writeFile(mock, '#!/bin/sh\n[ "$1" = app-server ] || exit 1\nexec /bin/cat\n', { mode: 0o700 });
  const proxy = spawn(shim, ["--codex-app-server"], { env: { ...env, PATH: root } });
  const lines = createInterface({ input: proxy.stdout })[Symbol.asyncIterator]();
  const next = async () => {
    const line = await Promise.race([lines.next(), delay(6000, null, { ref: false })]);
    assert.ok(line?.value, "app-server 响应超时");
    return JSON.parse(line.value);
  };
  const send = (message) => proxy.stdin.write(JSON.stringify(message) + "\n");
  try {
    const params = { threadId: "thread", turnId: "turn", itemId: "item" };
    const prompt = { id: "ask", method: "item/tool/requestUserInput", params: { ...params, questions: [{ id: "id1", question: "选项？", options: null }] } };
    const secret = { ...prompt, params: { ...params, questions: [{ ...prompt.params.questions[0], isSecret: true }] } };
    send(secret);
    assert.deepEqual(await next(), secret);
    send(prompt);
    const ask = await pending("thread");
    send({ id: 0, method: "item/commandExecution/requestApproval", params: { ...params, threadId: "second", command: "private-test" } });
    const cmd = await pending("second");
    assert.ok(!JSON.stringify(cmd).includes("private-test"));
    await answer(cmd, { decision: "allow-once" });
    assert.deepEqual(await next(), { id: 0, result: { decision: "accept" } });
    await answer(ask, { answers: [{ id: "id1", custom: "自定义" }] });
    assert.deepEqual(await next(), { id: "ask", result: { answers: { id1: { answers: ["自定义"] } } } });
    send({ id: 23, method: "item/fileChange/requestApproval", params });
    const cancel = await pending("thread");
    const resolved = { method: "serverRequest/resolved", params: { requestId: 23, threadId: "thread" } };
    send(resolved);
    assert.deepEqual(await next(), resolved);
    await until(async () => (await request(`interactions/${cancel.id}`)).body.interaction.state === "cancelled", "取消未同步");
  } finally {
    proxy.stdin.end();
    await once(proxy, "exit");
  }
}

async function smoke() {
  assert.equal(process.platform, "darwin", "此检查需要 macOS 图形登录会话");
  const app = resolve(process.argv[2] ?? "target/debug/islet-pet-desktop");
  const shim = resolve(process.argv[3] ?? join(dirname(app), "islet-hook"));
  const tempParent = await realpath(tmpdir());
  const root = await mkdtemp(join(tempParent, "islet-pet-smoke-"));
  const data = join(root, "data");
  const hosts = join(root, "hosts");
  const runtimeFile = join(data, "runtime", "ingress.json");
  const hookLog = join(data, "logs", "hook.log");
  const env = { ...process.env, ISLET_PET_HOME: data, ISLET_PET_HOSTS_HOME: hosts };
  const reserved = createServer();
  let child;
  let stopped;

  try {
    await mkdir(data);
    await mkdir(hosts);
    const hookSession = "shim-smoke-dual-host";
    const hookCwd = join(root, "synthetic project");
    const hookStart = { hook_event_name: "SessionStart", session_id: hookSession, cwd: hookCwd };
    await runHook(shim, env, "claude_code", hookStart);
    const offlineLog = await readFile(hookLog, "utf8").catch((error) => {
      if (error.code === "ENOENT") return "";
      throw error;
    });
    assert.ok(offlineLog.includes("runtime file"), "桌面未启动时，hook 转发失败只应写入本地诊断");
    const listening = once(reserved, "listening");
    reserved.listen(0, "127.0.0.1");
    await listening;
    const ingressPort = reserved.address().port;
    await writeFile(join(data, "settings.json"), JSON.stringify({ ingressPort, autoUpdateCheck: false, dockVisible: false, menuBarIcon: false, islandEnabled: false, petEnabled: false, codexAppServerInteractions: true }), { mode: 0o600 });

    child = spawn(app, [], {
      env,
      stdio: "ignore",
    });
    let spawnError;
    stopped = new Promise((done) => {
      child.once("close", done);
      child.once("error", (error) => { spawnError = error; });
    });

    const runtime = await until(async () => {
      if (spawnError) throw spawnError;
      if (child.exitCode !== null || child.signalCode !== null) throw new Error("桌面程序在启动阶段退出");
      try {
        return JSON.parse(await readFile(runtimeFile, "utf8"));
      } catch (error) {
        if (error.code !== "ENOENT") throw error;
      }
    }, "未生成本地入口运行时文件");
    assert.equal(runtime.pid, child.pid);
    assert.ok(Number.isInteger(runtime.port) && runtime.port > 0 && runtime.port <= 65535);
    assert.notEqual(runtime.port, ingressPort);
    assert.ok(typeof runtime.token === "string" && /^[\w-]{43}$/.test(runtime.token), "入口 token 无效");
    assert.equal((await stat(runtimeFile)).mode & 0o777, 0o600);

    const request = (path, { body, authorized = true } = {}) =>
      localRequest(runtime.port, authorized ? runtime.token : null, path, body);

    const health = await until(async () => {
      try {
        return await request("health", { authorized: false });
      } catch (error) {
        if (error.code !== "ECONNREFUSED") throw error;
      }
    }, "本地入口未就绪");
    assert.equal(health.status, 200);
    assert.equal(health.body.pid, child.pid);
    assert.equal(health.body.protocol, runtime.protocol);

    const event = {
      id: "smoke-question", host: "generic", sessionId: "smoke-session", kind: "question.requested",
      payload: { question: "继续吗？" }, reply: { blocking: true, timeoutMs: 10_000 },
    };
    const answer = { value: "yes" };
    const reply = { eventId: event.id, answer };
    assert.equal((await request("events", { body: event, authorized: false })).status, 401);
    assert.equal((await request("snapshot", { authorized: false })).status, 401);
    const initial = await request("snapshot");
    assert.equal(initial.status, 200);
    assert.deepEqual(initial.body.sessions, []);
    assert.equal(initial.body.pet.mood, "idle");

    const start = { id: "batch-start", sessionId: "batch-session", kind: "session.started" };
    const progress = { id: "batch-progress", sessionId: start.sessionId, kind: "progress.updated", payload: { progress: 42 } };
    for (const invalid of [{ kind: "unknown.event" }, { ...progress, v: runtime.protocol + 1 }]) {
      const rejected = await request("events", { body: [start, invalid] });
      assert.equal(rejected.status, 422);
      const unchanged = await request("snapshot");
      assert.equal(unchanged.status, 200);
      assert.equal(unchanged.body.revision, initial.body.revision, "无效批次不应应用第一条事件");
      assert.deepEqual(unchanged.body.sessions, []);
    }
    const batch = await request("events", { body: [start, progress, start] });
    assert.equal(batch.status, 202);
    assert.deepEqual(batch.body.results, [
      { eventId: start.id, status: "accepted" },
      { eventId: progress.id, status: "accepted" },
      { eventId: start.id, status: "duplicate" },
    ]);
    const progressed = await request("snapshot");
    assert.equal(progressed.status, 200);
    const batchSession = progressed.body.sessions.find((item) => item.id === start.sessionId);
    assert.equal(batchSession?.status, "working");
    assert.ok(Math.abs(batchSession.progress - 0.42) < 1e-6);

    const completion = await request("events", { body: {
      id: "smoke-other-host-completed", host: "codex", sessionId: start.sessionId,
      kind: "turn.completed", payload: { message: "Codex 测试通过" },
    } });
    assert.equal(completion.status, 202);
    const parallel = await request("snapshot");
    assert.equal(parallel.status, 200);
    assert.equal(parallel.body.sessions[0]?.host, "generic");
    assert.equal(parallel.body.pet.host, "generic");
    assert.equal(parallel.body.pet.mood, "working", "不应为另一个宿主的完成切走工作动画");

    const pending = request("events", { body: event });
    // Attach a handler immediately; failures still surface at the await below.
    pending.catch(() => {});
    await until(async () => {
      const snapshot = await request("snapshot");
      assert.equal(snapshot.status, 200);
      return snapshot.body.sessions.some((session) => session.pending?.eventId === event.id);
    }, "阻塞式问题没有进入待答状态");
    assert.equal((await request("reply", { body: reply, authorized: false })).status, 401);
    const duplicate = await request("events", { body: event });
    assert.equal(duplicate.status, 202);
    assert.deepEqual(duplicate.body.results, [{ eventId: event.id, status: "duplicate" }]);
    assert.equal((await request("reply", { body: reply })).status, 200);
    const result = await pending;
    assert.equal(result.status, 202);
    assert.deepEqual(result.body.results, [{ ...reply, status: "answered" }]);
    assert.equal((await request("reply", { body: reply })).status, 404);
    const answered = await request("snapshot");
    assert.equal(answered.status, 200);
    const session = answered.body.sessions.find((item) => item.id === event.sessionId);
    assert.equal(session?.status, "working");
    assert.equal(session.pending, undefined);

    const waitForPrompt = (id) => until(async () => {
      const snapshot = await request("snapshot");
      assert.equal(snapshot.status, 200);
      return snapshot.body.sessions.find((item) => item.pending?.eventId === id)?.pending;
    }, "未看到待答卡片");

    const superseded = { ...event, id: "smoke-superseded", reply: { blocking: true, timeoutMs: 4_000 } };
    const oldRequest = request("events", { body: superseded });
    oldRequest.catch(() => {});
    await waitForPrompt(superseded.id);
    const replacement = { ...event, id: "smoke-replacement" };
    const newRequest = request("events", { body: replacement });
    newRequest.catch(() => {});
    await waitForPrompt(replacement.id);
    const supersededResult = await oldRequest;
    assert.equal(supersededResult.status, 202);
    assert.deepEqual(supersededResult.body.results, [{ eventId: superseded.id, status: "cancelled" }]);
    assert.equal((await request("reply", { body: { eventId: superseded.id, answer } })).status, 404);
    const ended = await request("events", { body: { ...replacement, id: "smoke-end", kind: "session.ended", reply: undefined } });
    assert.equal(ended.status, 202);
    const cancelled = await newRequest;
    assert.equal(cancelled.status, 202);
    assert.deepEqual(cancelled.body.results, [{ eventId: replacement.id, status: "cancelled" }]);
    const endedSnapshot = await request("snapshot");
    const endedSession = endedSnapshot.body.sessions.find((item) => item.id === replacement.sessionId);
    assert.equal(endedSession?.status, "ended");
    assert.equal(endedSession.pending, undefined);

    const expires = { ...event, id: "smoke-timeout", sessionId: "timeout-session", reply: { blocking: true, timeoutMs: 1 } };
    const timeout = request("events", { body: expires });
    timeout.catch(() => {});
    const visiblePrompt = await waitForPrompt(expires.id);
    assert.equal(visiblePrompt.timeoutMs, 1000);
    const timedOut = await timeout;
    assert.equal(timedOut.status, 202);
    assert.deepEqual(timedOut.body.results, [{ eventId: expires.id, status: "timeout" }]);
    const expired = await request("snapshot");
    assert.equal(expired.status, 200);
    assert.equal(expired.body.sessions.find((item) => item.id === expires.sessionId)?.pending, undefined);
    assert.equal((await request("reply", { body: { eventId: expires.id, answer } })).status, 404);

    await runHook(shim, env, "claude_code", hookStart);
    await runHook(shim, env, "codex", { hook_event_name: "SessionStart", thread_id: hookSession, cwd: hookCwd });
    await runHook(shim, env, "claude_code", { ...hookStart, hook_event_name: "PermissionRequest", tool_name: "Read" });
    const observed = await request("snapshot");
    assert.equal(observed.status, 200);
    const hookSessions = observed.body.sessions.filter((item) => item.id === hookSession);
    assert.equal(hookSessions.length, 2, "真实 shim 应创建两个独立的同名会话");
    const claude = hookSessions.find((item) => item.host === "claude_code");
    const codex = hookSessions.find((item) => item.host === "codex");
    assert.equal(claude?.status, "waiting_permission");
    assert.equal(claude.cwd, hookCwd);
    assert.equal(claude.pending.kind, "permission.requested");
    assert.ok(claude.pending.question.includes("Read"));
    assert.equal(codex?.status, "idle");
    assert.equal(codex.cwd, hookCwd);
    assert.equal(codex.pending, undefined);
    assert.equal(observed.body.pet.host, "claude_code");
    assert.equal(observed.body.pet.mood, "waiting");

    await runHook(shim, env, "claude_code", { ...hookStart, hook_event_name: "SessionEnd" });
    const closed = await request("snapshot");
    assert.equal(closed.status, 200);
    const closedClaude = closed.body.sessions.find((item) => item.host === "claude_code" && item.id === hookSession);
    assert.equal(closedClaude?.status, "ended");
    assert.equal(closedClaude.pending, undefined);
    assert.equal((await request("reply", { body: { eventId: claude.pending.eventId, answer } })).status, 404);
    assert.ok((await readFile(hookLog, "utf8")) === offlineLog, "在线转发不应产生新诊断：shim 应在无人作答时收到成功状态");
    assert.deepEqual(await readdir(hosts), []);
    assert.equal((await request("hook-check", { authorized: false })).status, 401);
    assert.equal((await runFile(shim, ["--probe"], { env })).stdout.trim(), "islet-hook-v1");
    await interactiveSmoke({ shim, env, hosts, root, request });
  } finally {
    try {
      if (child?.pid && child.exitCode === null && child.signalCode === null) {
        child.kill("SIGTERM");
        if (!(await Promise.race([stopped.then(() => true), delay(2000, false, { ref: false })]))) {
          child.kill("SIGKILL");
          await stopped;
        }
      }
      if (reserved.listening) await promisify(reserved.close.bind(reserved))();
    } finally {
      assert.equal(dirname(root), tempParent, "隔离目录位置异常，跳过清理");
      assert.equal(await realpath(root), root, "隔离目录已被替换，跳过清理");
      await rm(root, { recursive: true });
    }
  }
  process.stdout.write("通过：空宿主目录启动、端口回退、鉴权、批量校验与去重、跨宿主桌宠状态、阻塞提问的答复/撤销/超时、真实 shim 在线转发、逐次授权与回答、撤销、app-server 和离线静默退出。\n");
}

await smoke();
