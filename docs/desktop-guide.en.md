# Desktop and integration guide

[简体中文](desktop-guide.md) · **English** · [繁體中文](desktop-guide.zh-TW.md) · [日本語](desktop-guide.ja.md)

[Home](../README.en.md) · [Local HTTP protocol](architecture.en.md) · [Companion device](../firmware/esp32-p4-companion/README.en.md)

## Windows and displays

Closing Settings only hides it. Open it from the expanded island or by double-clicking the pet.

### Language and app access

Settings → General → Language: choose Follow system (default), English, 简体中文, 繁體中文 or 日本語. The first supported preferred system locale is used, or English if none match. App language follows the selection immediately in all desktop windows and persists on restart. Restart after changing OS language preferences. Host-provided text, third-party pet packs and board UI remain unchanged.

General → App access has independent Show icon in Dock and Show icon in menu bar switches. Hiding Dock does not quit the app or hide the island/pet. Click the menu bar icon to open Settings. If both icons are hidden, use the island or pet; if both floating windows are also disabled, relaunch the app to bring Settings back via macOS's reopen event.

![General settings](assets/en/settings-general.png)

### Updates, in-app installation and PKG fallback

About & Updates checks after launch and every 24 hours by default. It only notifies; Check now remains available when automatic checks are off.

Signed in-app updates are available starting with v0.2.1. Earlier versions have no built-in update public key; quit and install the current PKG or DMG manually. The PKG installs directly in Applications. The app is ad-hoc signed, PKG has no Apple Installer signature; neither is notarized. Verify the SHA-256 checksum. If blocked on first launch, prefer System Settings → Privacy & Security → Open Anyway for that file.

Stable excludes drafts and prereleases. Preview also includes newer stable releases. The About tab shows an update badge. Download & install downloads the selected version, verifies its signature and version binding, replaces the app and requests a restart. Recheck after changing channel or proxy.

Pending interactions, answers not yet acknowledged by the host, pairing or data transfer delay installation. Recent host activity also causes a short wait. Cancel during downloading or waiting; do not quit once replacement starts. Use Download PKG or the DMG from release history for permission, network or signature failures.

The update proxy supports system, manual HTTP/HTTPS/SOCKS5/SOCKS5H and direct mode. Queries, manifests and updater downloads share it; browser PKG/DMG downloads use browser settings.

The First launch & system security section shows Gatekeeper status. Advanced controls are collapsed by default. Allowing all sources affects the entire Mac and requires explicit confirmation and administrator authentication. New macOS versions may only reveal the Anywhere option in System Settings. Refresh afterwards and restore Gatekeeper to re-enable protection. Managed computers may restrict this operation.

### Dynamic Island and desktop pet

On macOS the island sits in the menu bar center. On notched displays it aligns with the camera area using system geometry, with equal wings on both sides. Approaching the menu bar retracts the wings and extends a clickable status row below the notch. On notchless displays the rounded capsule moves down as the pointer approaches.

Dynamic Island → Display allows per-display hover/click expansion, notch alignment and protrusion. The default hover preview opens after 350 ms and closes 300 ms after leaving. Click the notch, status row or preview to pin details. All displays share one detail panel. In Display & interaction, set Click outside (default, button hidden) or Click collapse button for pinned details. Hide when idle keeps the island available when activity resumes, or open details from display settings.

The capsule and the row below a notch use one line with equal end padding. Icons and status sit on the left, with progress or a count on the right. When space is tight, icons shrink and a `+N` indicator represents additional platforms if it fits.

- **Adaptive width** is available on displays without a notch. The default range is 144–280 pt. Both limits can be set between 80 and 480 pt. The capsule grows equally on both sides of its configured center and waits 400 ms before shrinking (adjustable from 0 to 3,000 ms). Rotation reserves space for the wider group. An existing manual width stays fixed until you enable Adaptive width.
- **Menu bar clearance** lets you set the approach delay (default 0 ms), return delay (200 ms) and duration of each move (240 ms) for each display. Shorter durations move faster. Displays without a notch also have a gap below the menu bar (default 6 pt). Select Preview movement to try one cycle on the selected display. Reduced motion limits moves to 140 ms. Turning animation off makes moves instant and retains the delays.
- Restore automatic dimensions keeps your timing. Reset timing for this display restores the shrink and movement timers while keeping the dimensions.

When working and pending coexist, the island rotates every five seconds by default. New requests take priority; an orange dot marks pending requests while the working group is shown. Details prioritize pending items. Each group displays only its unique platform icons. Status display controls interval and platform icons.

Size and corners transition continuously, with status text fading in/out. Notched displays retain bottom corner rounding when collapsed. Animation offers spring, reduced and off modes across displays; by default it honors macOS Reduce Motion and disables animation in Low Power Mode. Each behavior can be disabled separately.

![Island settings](assets/en/settings-island.png)

Drag the pet across displays; on release it stays fully in the usable area of the target display. Double-click opens Settings. Desktop Pet → Display & motion controls visibility, scale and reduced motion (also affects companion devices). Text size adjusts the bubble (10–20 px) and status · platform line (8–16 px) separately, with live preview. Restore default text sizes resets them to 11/8 px without changing position or scale.

![Pet settings](assets/en/settings-pet.png)

### Preview without any host

Open Settings → Preview. Try Start a task, Advance to 64%, Ask a question, permission, success and failure. Reset demo clears only simulated sessions, preserving real tasks and pending requests.

![Preview](assets/en/settings-preview.png)

Alternatively copy the local endpoint, event URL, token, curl sample or hook command from Integrations → Generic HTTP / CLI. The example below uses uv to read the runtime file.

```bash
RUNTIME="${ISLET_PET_HOME:-$HOME/.islet-pet}/runtime/ingress.json"
TOKEN=$(uv run --no-project python -c 'import json, sys; print(json.load(open(sys.argv[1]))["token"])' "$RUNTIME")
PORT=$(uv run --no-project python -c 'import json, sys; print(json.load(open(sys.argv[1]))["port"])' "$RUNTIME")
curl --noproxy 127.0.0.1 -fsS -X POST "http://127.0.0.1:$PORT/v1/events" \
  -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"kind":"turn.completed","host":"generic","sessionId":"my-agent","payload":{"message":"Task complete"}}'
```

See [architecture and event protocol](architecture.en.md). GET /v1/health needs no authentication.

## AI host integrations (optional)

1. When running from source, build islet-hook alongside the desktop binary. In Integrations, choose Detect again, inspect authentication and preflight (configuration read/write/format, hook path, disabled status, available version hints and recent events; version hints may be historical).
2. Select a host. Notify only is the default. Choose the supported approval, question or pre-tool mode to enable replies. Existing configuration is backed up under `~/.islet-pet/backups/`; update the hook path after moving the app.
3. Review and trust commands in the host and reload as required. Start a local session, then detect again. Events received means a message arrived in this app run, not that all hook permissions are granted. The app does not trust hooks on your behalf.
4. Switch to Notify only to stop replies; uncheck to remove app-managed entries. Both cancel undelivered requests for that hook channel. Codex app-server is independent.

| Host | User configuration | Per-request support |
| --- | --- | --- |
| Claude Code CLI/Desktop | `~/.claude/settings.json` | Local `PermissionRequest` and `AskUserQuestion`; remote SSH needs remote configuration |
| Codex CLI/Desktop | `~/.codex/hooks.json` | `PermissionRequest`; review in `/hooks`. App reads `config.toml` only |
| WorkBuddy Desktop | `~/.workbuddy/settings.json` | Approvals/questions require `PermissionRequest` and `updatedInput` |
| WorkBuddy Code CLI / CodeBuddy | `~/.codebuddy/settings.json` | Hook v1.16+; same fields required |
| Gemini CLI | `~/.gemini/settings.json` | `BeforeTool` gate, host retains final checks |
| Antigravity | `~/.gemini/config/hooks.json` | `PreToolUse` gate, host retains final checks |
| DeepSeek Harness | Read-only `~/.dsh/profiles/*/package.json` | Questions/approvals after enabling the [Host-only bridge](../integrations/deepseek-harness/README.en.md) |
| Generic HTTP / CLI | Local `/v1/interactions` | Caller-created questions/approvals; legacy `reply.blocking` also supported |

Native hooks wait up to 55 seconds. Check tool actions in the host before Allow once or Deny. Answer each question explicitly. If the app is offline or declines to receive a request, the host handles it normally. After acceptance, timeout, cancellation, loss of connection or invalid answers cause denial/cancellation, never automatic permission. If a host terminates its hook early, subsequent behavior follows the host. Refer to host records for execution results.

### Codex CLI load check and app-server

Test Codex CLI loading generates seven entries in a temporary directory and starts an independent `codex app-server` using `hooks/list`. No login or model turn is needed. It tests CLI version and entry recognition, not actual trust; verify trust/execution in `/hooks`.

To handle questions in clients that support custom stdio launch commands, enable command approval, file approval and questions under Codex app-server. Copy the provided launch command, e.g. `/path/to/islet-hook --codex-app-server`. The client PATH must contain `codex`. Only sessions launched through this proxy are covered; it cannot take over existing Codex Desktop sessions.

The proxy waits up to five minutes, returning command/file approval or structured answers by request ID. Private questions, mandatory human review, expanded permission scopes and unsupported requests are passed back to the original client. Turning off the switch cancels undelivered proxy requests.

### DeepSeek Harness

Install and enable the [Host-only bridge](../integrations/deepseek-harness/README.en.md) in the target profile. The desktop app only detects its manifest read-only. Confirm it in the host after reload. Isolated config and simulated input tests exist; real DeepSeek Harness end-to-end session validation is not complete.

## Run from source

Use Rust stable, Xcode Command Line Tools, Node.js 22 and pnpm 10. From the repository root:

```bash
pnpm install --frozen-lockfile
cargo build -p islet-hook
pnpm --filter @islet-pet/desktop build
cargo run -p islet-pet-desktop
```

For Vite development mode (beforeDevCommand runs npm run dev):

```bash
cd apps/desktop && ./node_modules/.bin/tauri dev
```

Local files: `~/.islet-pet/settings.json` (preferences, Unix 0600); `~/.islet-pet/runtime/ingress.json` (0600, port/token/pid); `~/.islet-pet/logs/hook.log` (local delivery diagnostics, no token). Directly running `target/debug/islet-pet-desktop` uses the frontend embedded at the last Rust build, so rebuild both after frontend changes.

### Host-free smoke tests on macOS

```bash
pnpm --filter @islet-pet/desktop build
cargo build --locked -p islet-pet-desktop -p islet-hook
node scripts/smoke-macos.mjs
```

Run in a logged-in graphical macOS session. The script uses temporary app and host directories, starts an independent process and verifies port fallback, authentication, deduplication, observation, one-time approval, structured answers, revocation and cancellation. It invokes the real hook with simulated host and app-server input, never installing actual hooks. Optional args are desktop and hook binary paths. For offline tests use `cargo test --workspace --locked`.

### Hook forwarding without changing host config

With an isolated running app:

```bash
printf '%s' '{"hook_event_name":"SessionStart","session_id":"manual-1","cwd":"/tmp/demo"}'   | ./target/debug/islet-hook --host claude_code
```

## Local packaging

```bash
pnpm package:macos
# For signed in-app update artifacts, specify the project key and password:
TAURI_SIGNING_PRIVATE_KEY_PATH="$KEY_PATH" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$KEY_PASSWORD" pnpm package:macos
pnpm release:manifest
bash scripts/verify-macos-release.sh
```

The Apple silicon packaging script creates PKG/DMG and SHA-256 files under release/, with the hook embedded. It ad-hoc signs the app/hook and generates version-bound update signatures. Verification mounts the DMG read-only, expands the PKG and verifies/replaces the update in a temporary directory. The signing key must match the embedded public key. Each release tag has its own latest.json. The macOS ARM64 GitHub Actions release workflow is manually dispatched on a version tag with TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD configured; select preview for prereleases.
