import { mkdtemp, mkdir, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import http from "node:http";

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function send(res, status, body) {
  if (res.destroyed || res.writableEnded) return;
  res.writeHead(status, { "content-type": "application/json" });
  res.end(JSON.stringify(body));
}

function readJson(req) {
  return new Promise((resolve) => {
    const chunks = [];
    req.on("data", (chunk) => chunks.push(chunk));
    req.on("end", () => {
      try {
        resolve(JSON.parse(Buffer.concat(chunks).toString("utf8") || "null"));
      } catch {
        resolve(null);
      }
    });
    req.on("error", () => resolve(null));
  });
}

/**
 * Loopback mock of Islet Pet's ingress protocol. It deliberately implements
 * no persistence or host logic; tests use it to exercise the bridge client.
 */
export class MockIsletPet {
  constructor() {
    this.token = "test-token-not-a-real-secret";
    this.interactions = new Map();
    this.events = [];
    this.requests = [];
    this.mode = {
      dropCreateResponse: false,
      failWait: false,
      failAck: false,
      holdWaitResponse: false,
    };
    this.closed = false;
    this.server = http.createServer((req, res) => {
      void this._handle(req, res);
    });
  }

  async start() {
    await new Promise((resolve, reject) => {
      this.server.once("error", reject);
      this.server.listen(0, "127.0.0.1", resolve);
    });
    this.port = this.server.address().port;
    this.home = await mkdtemp(join(tmpdir(), "islet-pet-bridge-test-"));
    await mkdir(join(this.home, "runtime"), { recursive: true });
    await this.writeRuntime();
    return this;
  }

  async writeRuntime() {
    await writeFile(
      join(this.home, "runtime", "ingress.json"),
      JSON.stringify({
        port: this.port,
        token: this.token,
        protocol: 1,
        pid: process.pid,
        startedAt: Date.now(),
      }),
      { mode: 0o600 },
    );
  }

  async stop() {
    this.closed = true;
    this.server.closeAllConnections?.();
    await new Promise((resolve) => this.server.close(resolve));
    if (this.home) await rm(this.home, { recursive: true, force: true });
  }

  interactionList() {
    return [...this.interactions.values()];
  }

  answer(id, answer) {
    const current = this.interactions.get(id);
    if (!current) throw new Error(`unknown interaction ${id}`);
    current.state = "answered";
    current.answer = structuredClone(answer);
  }

  _view(interaction) {
    const { answer, payload, ...view } = interaction;
    return view;
  }

  async _handle(req, res) {
    const url = new URL(req.url, "http://127.0.0.1");
    const path = url.pathname;
    const method = req.method;
    this.requests.push({ method, path });
    if (req.headers.authorization !== `Bearer ${this.token}`) {
      send(res, 401, { ok: false, error: "unauthorized" });
      return;
    }

    if (method === "POST" && path === "/v1/events") {
      const event = await readJson(req);
      this.events.push(event);
      send(res, 200, { ok: true });
      return;
    }
    if (method === "POST" && path === "/v1/interactions") {
      const request = await readJson(req);
      if (!request || typeof request.id !== "string") {
        send(res, 422, { ok: false, error: "invalid" });
        return;
      }
      const existing = this.interactions.get(request.id);
      if (existing) {
        const same = JSON.stringify(existing.payload) === JSON.stringify(request);
        send(res, same ? 200 : 409, { ok: true, interaction: this._view(existing) });
        return;
      }
      const interaction = {
        id: request.id,
        host: request.host,
        sessionId: request.sessionId,
        kind: request.kind,
        questions: request.questions ?? [],
        permission: request.permission,
        state: "pending",
        answer: null,
        createdAt: Date.now(),
        expiresAt: Date.now() + 30 * 60 * 1000,
        payload: structuredClone(request),
      };
      this.interactions.set(request.id, interaction);
      if (this.mode.dropCreateResponse) {
        res.destroy();
        return;
      }
      send(res, 202, { ok: true, interaction: this._view(interaction) });
      return;
    }

    const match = /^\/v1\/interactions\/([^/]+)(?:\/(wait|answer|cancel|ack))?$/.exec(path);
    if (!match) {
      send(res, 404, { ok: false, error: "not found" });
      return;
    }
    const id = decodeURIComponent(match[1]);
    const action = match[2] ?? "";
    const interaction = this.interactions.get(id);
    if (!interaction) {
      send(res, 404, { ok: false, error: "not found" });
      return;
    }

    if (method === "GET" && action === "") {
      send(res, 200, { ok: true, interaction: this._view(interaction) });
      return;
    }
    if (method === "GET" && action === "wait") {
      if (this.mode.failWait) {
        send(res, 500, { ok: false, error: "test wait failure" });
        return;
      }
      const requested = Number.parseInt(url.searchParams.get("waitMs") ?? "0", 10);
      const waitMs = Number.isFinite(requested) ? Math.min(25_000, Math.max(0, requested)) : 0;
      const deadline = Date.now() + waitMs;
      for (;;) {
        if (this.closed || res.destroyed) return;
        if (interaction.state !== "pending") {
          if (this.mode.holdWaitResponse) {
            await sleep(10);
            continue;
          }
          send(res, 200, {
            ok: true,
            id,
            status: interaction.state,
            ...(interaction.state === "answered" ? { answer: interaction.answer } : {}),
          });
          return;
        }
        if (Date.now() >= deadline) {
          send(res, 200, { ok: true, id, status: "pending" });
          return;
        }
        await sleep(Math.min(10, Math.max(1, deadline - Date.now())));
      }
    }
    if (method === "POST" && action === "answer") {
      const answer = await readJson(req);
      const body = answer ?? {};
      if (interaction.state === "pending") {
        interaction.state = "answered";
        interaction.answer = body;
        send(res, 200, { ok: true, status: "answered" });
        return;
      }
      if (interaction.state === "answered") {
        const same = JSON.stringify(interaction.answer) === JSON.stringify(body);
        send(res, same ? 200 : 409, { ok: true, status: interaction.state });
        return;
      }
      if (interaction.state === "cancelled" || interaction.state === "expired") {
        send(res, 410, { ok: false, status: interaction.state });
        return;
      }
      send(res, 409, { ok: false, status: interaction.state });
      return;
    }
    if (method === "POST" && action === "cancel") {
      if (interaction.state === "pending" || interaction.state === "answered") {
        interaction.state = "cancelled";
        interaction.answer = null;
      }
      const ok = interaction.state === "cancelled" || interaction.state === "expired";
      send(res, ok ? 200 : 409, { ok, status: interaction.state });
      return;
    }
    if (method === "POST" && action === "ack") {
      if (this.mode.failAck) {
        send(res, 500, { ok: false, error: "test ack failure" });
        return;
      }
      const body = (await readJson(req)) ?? {};
      if (interaction.state === "answered") {
        interaction.state = body.delivered === true ? "confirmed" : "failed";
        if (interaction.state === "failed") interaction.answer = null;
        send(res, 200, { ok: true, status: interaction.state });
        return;
      }
      if (
        (interaction.state === "confirmed" && body.delivered === true) ||
        (interaction.state === "failed" && body.delivered === false)
      ) {
        send(res, 200, { ok: true, status: interaction.state });
        return;
      }
      send(res, 409, { ok: false, status: interaction.state });
      return;
    }
    send(res, 404, { ok: false, error: "not found" });
  }
}
