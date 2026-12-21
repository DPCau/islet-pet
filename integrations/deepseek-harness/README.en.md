# Islet Pet · DeepSeek Harness bridge

[简体中文](README.md) · **English** · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md)

[Home](../../README.en.md)

Optional **Host-only** plugin for showing DeepSeek Harness questions and per-request tool permissions in Islet Pet and returning your explicit answers or decisions. Both applications work independently without it.

## Install and enable

Requires DeepSeek Harness ^0.3.0-rc.3 and a running Islet Pet with the interaction protocol. From the repository root, replace `<profile>` with your actual profile:

```sh
dsh plugin --profile <profile> add ./integrations/deepseek-harness
```

DSH manages the directory link and profile bundle entry. Islet Pet only detects dsh-islet-pet-bridge read-only; it never installs it or edits DSH config. Reload/restart DSH and verify the bridge is enabled in its plugin page; do the same after updating. Remove with:

```sh
dsh plugin --profile <profile> remove dsh-islet-pet-bridge
```

For plugin-index installations follow the host's own instructions. No npm package or automatic installer is distributed here.

## Behavior

### Questions

Only normal blocking user questions are handled. Requests with wait, timeout (or timeoutMs) or intent are passed through unchanged, e.g. planning/review interactions. Islet Pet shows original question order, options, single/multiple selection and custom input; every question must be answered or explicitly skipped. Empty answers are not skips. The bridge validates original IDs/labels, selection constraints and custom text before returning; invalid answers mark delivery failed and fail the tool, not invent a replacement answer.

### Permissions

Allow once applies only to the current request; Deny rejects it. There is no always-allow rule. After confirmation the bridge returns allowed-once or rejected. Actual execution is determined by DSH; confirmed does not mean executed.

### Failure and cancellation

- If the app is offline, the runtime file/token is unavailable/invalid, the request is explicitly declined before acceptance, or unsupported, call next() to hand it back to the host answerer.
- After the app accepts, never call next(). On loss of connection, invalid answer, expiry or delivery failure, return unavailable for permissions or throw for questions. Never invent answers, allow or skip automatically.
- On cancellation, agent disposal or plugin unload, best-effort cancel the record and return cancelled for permission or throw a cancellation error for a question. Even an earlier allow selection must not be returned after abort.
- Abort after selection but before delivery confirmation cancels the record. Once confirmed it cannot be withdrawn; the bridge still returns cancelled rather than allow.

If creation response is lost, query `GET /v1/interactions/<id>` using the same generated ID. Confirmed acceptance means continue waiting without asking again. If the lookup also loses connection, hand back to the host, which can cause a second prompt if creation actually succeeded. This is an unavoidable client-side race; **confirmed acceptance never falls back**.

## Observation and privacy

Only live events of the installed profile are observed; no session files/history read. Authenticated loopback HTTP sends start/end, initial cwd, human submission without prompt text, processing and tool start/finish (bounded tool name only), completion/failure/cancellation (no model output or raw errors), pending questions and one-time permissions (tool name and optional reason, no arguments).

Interactions are in memory, expire by default after 30 minutes and cannot be answered after expiry/cleanup. They are not logged or committed. Use only in a trusted local environment because pending question text is visible to Islet Pet. State notifications are best effort, dropped while offline, never replayed; bounded queue of 64 drops oldest state events. Questions/permissions bypass that queue.

## Limitations

- Host-only bundle applies to one profile; never shares or forwards answers to other hosts.
- Depends on DSH ^0.3.0-rc.3 session/event, agent/created, agent/disposed, approval/request and user-questions/request. Revalidate after upgrading; incompatible requests return to host, changed APIs may disable bridging.
- Requires running local Islet Pet for interactive answers, no remote or retrospective answers.
- No full session, model output, tool args/results or usage collection; no history playback.
- Isolated install via dsh plugin --profile `<name>` add and --dump-config manifest checks passed. Real running DSH enablement, questions and permission round trips are not yet validated. Automated behavior tests use a mock local HTTP app; verify real questions and approvals in an isolated profile before relying on it.

## Development and tests

Node.js 22+, no third-party dependencies:

```sh
node --test integrations/deepseek-harness/tests/*.test.mjs
```

Tests cover exact mapping, fallback and abort, lost responses, acknowledgment failure, event mapping/redaction, queue bounds and Cordis listener cleanup. They use temporary directories and loopback mock servers on random ports, never real ~/.dsh or ~/.islet-pet.

index.js is the Cordis entry (ctx.effect cleanup); bridge.js is the HTTP client, bounded queue and bridge logic; cordis.patch.yml, package.json, locale/ and icon.svg are metadata, text and icon.
