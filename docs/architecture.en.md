# Architecture and event protocol

[简体中文](architecture.md) · **English** · [繁體中文](architecture.zh-TW.md) · [日本語](architecture.ja.md)

This document describes the current source and local HTTP interface. See [README](../README.en.md) for installation and release compatibility.

## Components and data flow

```text
Host hooks / Codex proxy ─┐
DeepSeek Harness plugin ──┼→ Local HTTP ingress → Session machine / interactions → Tauri snapshot → Island / Pet
Generic HTTP clients ─────┘
```

- `apps/desktop` uses Tauri 2, Rust and React for island, pet and settings windows.
- `crates/islet-core` defines normalized events, session state and structured interactions. Sessions are keyed by (host, sessionId); sessions, recent events and interactions are in memory.
- `crates/islet-hosts` detects hosts and installs/removes app-marked hooks at the user's request. Missing hosts do not affect startup. See the [integration guide](desktop-guide.en.md).
- `crates/islet-hook` forwards state to /v1/events?source=hook by default; failures produce local diagnostics and a silent exit. Ordinary events exclude prompts, question bodies, model output, tool arguments and results. Explicit --interact enables supported structured interactions. --codex-app-server offers an optional stdio JSON-RPC proxy.
- `integrations/deepseek-harness` is an optional Host-only Cordis plugin. It uses authenticated local HTTP for structured questions/permission requests and sends state events without user text, model output, arguments or results. See [plugin instructions](../integrations/deepseek-harness/README.en.md).

Windows read a Rust snapshot, subscribe to islet://snapshot and use polling as a fallback. App-generated text is localized using the selected desktop language; original host text and protocol values are preserved.

## Local HTTP ingress

Listens exclusively on 127.0.0.1, default port 47321, trying the next 19 ports if busy. The actual port and fresh startup token are in `~/.islet-pet/runtime/ingress.json` (Unix mode 0600). ISLET_PET_HOME overrides the app data directory.

| Endpoint | Purpose | Authentication |
| --- | --- | --- |
| `GET /v1/health` | App and protocol versions | None |
| `GET /v1/hook-check` | Local auth and protocol check via islet-hook --probe | Bearer token |
| `POST /v1/events` | Submit normalized events | Bearer token |
| `GET /v1/snapshot` | Read current sessions, pending events and interactions | Bearer token |
| `POST /v1/reply` | Submit {"eventId":"…","answer":…} | Bearer token |
| `POST /v1/interactions` | Create structured question or permission request (idempotency below) | Bearer token |
| `GET /v1/interactions/{id}` | Read interaction without submitted answer | Bearer token |
| `GET /v1/interactions/{id}/wait` | Wait until leaving pending or waitMs expires | Bearer token |
| `POST /v1/interactions/{id}/answer` | Submit answers or one-time decision | Bearer token |
| `POST /v1/interactions/{id}/cancel` | Cancel a cancellable interaction | Bearer token |
| `POST /v1/interactions/{id}/ack` | Host confirms delivery/non-delivery | Bearer token |

Use Content-Type: application/json and `Authorization: Bearer <token>` for authenticated requests.

### Event format

```json
{"v":1,"id":"demo-completed-1","host":"generic","surface":"cli","sessionId":"demo","kind":"turn.completed","payload":{"message":"Task completed"}}
```

| Field | Meaning |
| --- | --- |
| kind | Required dotted event name below |
| v | Protocol 1; omitted or 0 uses current version |
| id | Optional idempotency key; generated if absent |
| ts | Unix ms; positive values below 10^12 treated as seconds; reception time if absent |
| host | claude_code, codex, workbuddy, workbuddy_cli, antigravity, gemini, dsh or generic (default) |
| surface | cli (default), desktop or ide |
| sessionId | Session ID; defaults to `<host>-default` |
| title, cwd | Optional title and working directory |
| payload | Optional event-specific data |
| reply | Optional blocking and timeoutMs |

Event kinds: `session.started`, `session.ended`, `prompt.submitted`, `activity.started`, `activity.finished`, `permission.requested`, `question.requested`, `progress.updated`, `turn.completed`, `turn.failed`, `turn.cancelled`, `notice`, `heartbeat`.

POST /v1/events takes one object or an array of up to 64, body limit 2 MiB. Events apply in input order only after the entire batch validates; invalid fields return 422. Success returns 202 with results; normal status accepted, repeated ID duplicate.

### Host preflight and per-request interaction

Integrations reads configuration and checks format, write permissions, managed entries, disabled flags and available versions, and probes the authenticated ingress with the local hook. The Codex CLI test performs initialize and hooks/list in temporary HOME and CODEX_HOME without copying config, login or trust records. hooks.state is a hint; the host determines real trust.

Native hooks set source=hook, the Codex proxy source=codex-app-server. Creation and wait must use the same source; all sources require Bearer authentication. The app checks channel enablement before receiving and delivering. Revocation cancels only undelivered interactions for that source/host. Generic clients and DSH omit source.

| Input | Output / constraints |
| --- | --- |
| Claude Code, WorkBuddy, CodeBuddy PreToolUse / AskUserQuestion | hookSpecificOutput.updatedInput retains original question; answers keyed by original question text, multiple labels comma-joined. permissionDecision: allow only for complete valid answers |
| Above hosts and Codex PermissionRequest | hookSpecificOutput.decision.behavior = allow or deny; no stored rules |
| Gemini CLI BeforeTool, Antigravity PreToolUse | decision: allow continues normal checks, deny denies; question tools left to host |
| Codex item/commandExecution/requestApproval, item/fileChange/requestApproval | accept or decline by RPC ID, cancel on cancellation |
| Codex item/tool/requestUserInput | answers by question ID; private questions passed through; RPC error on cancellation |

Native hooks wait 55 s; configured execution timeout is 65 s (65000 ms for Gemini CLI). Proxy waits five minutes, handles up to 32 requests concurrently, and cancels relevant waits on serverRequest/resolved or turn/completed. Accepted requests never fall back to another answerer after failure. Answer each question explicitly. Delivery confirmation means written to the host channel, not tool execution. Host policy governs behavior after the process is killed or host times out.

### Blocking event replies

Generic HTTP callers may set `"reply":{"blocking":true,"timeoutMs":120000}` on question.requested or permission.requested. The event waits before subsequent events in that batch. After an app or /v1/reply answer, its result status is answered with answer. This does not decide native host permissions.

Default HTTP wait 120 seconds, clamped to 1–600 seconds. Without an answer the result status is timeout. This compatibility path coexists independently with the structured interaction API below, which is used by adapters such as DSH.

## Structured questions and one-time permissions

For callers that explicitly wait for users, the island displays pending items, records the selection and lets the host poll/long-poll. It does not execute tools or remember permissions.

Question request example:

```json
{
  "id": "islet-7d1d9b6d-2c2f-4f6e-9c8e-6a8d1e2f3a4b",
  "host": "dsh",
  "sessionId": "session-123",
  "kind": "question",
  "questions": [
    {
      "id": "package-manager",
      "header": "Package manager",
      "question": "Which one?",
      "options": [{"label": "npm"}, {"label": "pnpm"}],
      "multiSelect": false,
      "allowOther": true
    }
  ],
  "expiresInMs": 1800000
}
```

Permission request uses `"kind":"permission"` and `"permission":{"toolName":"bash","reason":"Run tests"}`, no questions. If id is omitted it is generated. Creation returns 202 {ok:true,interaction}; same id and same content returns 200; different content 409. expiresInMs defaults to 30 min, clamped to 1 s–1 h. Original question text and option labels are stored without trimming or truncation; other display fields are trimmed and length-limited. Question IDs and labels must be unique. Counts, text and custom answers have bounds; validate before creation.

States: pending, answered, confirmed, cancelled, expired, failed.

- New requests are pending. Submission makes them answered; /ack with delivered:true makes confirmed, false makes failed. Confirmed only means the host received the answer, not tool execution or permission.
- Pending or answered can be cancelled or expire. Terminal records remain about 15 s for lookup.
- GET /v1/interactions/{id}/wait?waitMs=… defaults to 0, max 25000; leaving pending returns {ok:true,id,status,answer?}; timeout still returns pending, **not a skip or empty answer**. Only answered includes answer. Loop until resolved.
- GET /v1/interactions/{id} and snapshot omit submitted answers.

Question answer:

```json
{"answers":[{"id":"package-manager","selected":["pnpm"]}]}
```

Each question appears exactly once in any order. selected labels match original options exactly with no duplicates. Single choice allows at most one label, or selected:[] with custom text; multiple choice can have both. Explicit skip is selected:[] without custom. No answer is not an implicit skip. custom is trimmed, max 4000 characters. Map using original IDs and labels.

Permission answers are exactly {"decision":"allow-once"} or {"decision":"reject"}, without answer items; no always-allow or remember. Invalid answers return 422, state conflict 409, cancelled/expired 410, unknown id 404; identical repeated answers are idempotent. Cancellation, agent disposal or plugin unload must return cancelled or fail the question, never allow.

Other codes: /answer success 200 {ok:true,status}; /cancel takes no body, returns 200 for cancellable and already cancelled/expired, 409 for confirmed/failed; /ack body {"delivered":true|false} transitions answered to confirmed/failed only. Authentication failure 401, validation failure 422, error {ok:false,error}.

Records are in memory and cannot be answered after restart or expiration. Adapters take over only on confirmed creation; once taken over do not fall back; fail closed on invalid answer/loss of connection; best-effort cancel and discard results on abort/unload. If creation response is lost, GET by generated id can check acceptance. If that query also fails, duplicate prompting is an unavoidable race.

## Windows and data

Island and pet are transparent always-on-top windows; Settings is normal. Preferences and pet position are stored in `~/.islet-pet/settings.json`. Host configs are backed up in `~/.islet-pet/backups/` before changes. Hook diagnostics go to `~/.islet-pet/logs/hook.log`. Local pet packs are read-only under `~/.islet-pet/pets/`; see [pack format](pet-format.en.md).
