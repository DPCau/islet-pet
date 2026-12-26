# Islet Pet

[简体中文](README.md) · **English** · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md)

See AI task progress at the top of your Mac. Questions and permission requests can be handled by expanding the Dynamic Island. The desktop pet reacts to session state and also works on its own.

**[Download the latest stable macOS ARM64 PKG / DMG and SHA-256 checksums](https://github.com/DPCau/islet-pet/releases/latest)** · [All releases](https://github.com/DPCau/islet-pet/releases)

This README follows the current source; the download page and its release notes describe the latest published stable version.

For Apple silicon Macs only. The app is ad-hoc signed, the PKG has no Apple Installer signature, and neither is notarized. [Verify your download](#installation-and-first-use) before opening it.

<p align="center">
  <img src="docs/assets/en/island-collapsed.png" alt="Collapsed island with pending requests from two sources" width="180">
</p>

| Codex question | Claude Code permission request |
| :---: | :---: |
| <img src="docs/assets/en/island-expanded.png" width="390" alt="Choose an answer or type your own"> | <img src="docs/assets/en/island-permission.png" width="390" alt="Review the tool and choose Allow once or Deny"> |

Native hooks notify by default. The Codex question above comes from the [app-server integration](docs/desktop-guide.en.md#codex-cli-load-check-and-app-server); Claude Code approval requires per-request interaction to be enabled. Images are headless renders of the current UI with sample sessions and settings. The actual collapsed island on macOS varies with the display and notch.

## Installation and first use

**Upgrading from v0.2.1 or later:** download and install from About & Updates. v0.2.0 and earlier lack the built-in update public key; quit the old version and install the current PKG or DMG manually.

1. Download the PKG and checksum into the same directory. Run `shasum -a 256 -c Islet-Pet-0.2.4-macOS-arm64.pkg.sha256` there (replace the example filename with your downloaded version). Confirm the output is `OK`.
2. Open the PKG and follow the installer. The app is placed directly in Applications; the DMG is an alternative recovery/install option.
3. If macOS blocks it, verify the source and use System Settings → Privacy & Security → Open Anyway for the specific file. Keep system-wide protection enabled.
4. Double-click the pet to open Settings. Choose Preview in the sidebar, then Start a task, Advance to 64%, and Ask a question. No AI host is needed. Reset demo removes only simulated sessions.

| Track progress | Waiting for your answer |
| :---: | :---: |
| <img src="docs/assets/en/island-progress.png" width="400" alt="Progress and recent activity"> | <img src="docs/assets/en/pet-nori.png" width="220" alt="Built-in pet waiting for a reply"> |

## Appearance and windows

In Settings → General → Language, choose Follow system (default), English, 简体中文, 繁體中文, or 日本語. Changes apply immediately to Settings, the Dynamic Island and the pet and persist across launches. Follow system selects the first supported preferred system language, falling back to English. Restart the app after changing system language preferences. Original host text, third-party pet packs and the physical companion interface are not translated by this setting.

Choose Auto, Light or Dark in General. Auto follows the system; changes are immediate. The island stays black, with orange for pending requests and blue for progress.

![General settings: language, appearance and app access](docs/assets/en/settings-general.png)

- **Dynamic Island:** enable per display, preview on hover or expand on click. On macOS, Dynamic Island → Display & interaction offers Click outside (default, no collapse button) or Click collapse button. Hover previews still close when the pointer leaves; clicking inside pins them open. Size, corners and status transitions animate continuously. Hide when idle, customize icons, motion and notch alignment.
- **Width and movement** are adjustable for each display under Settings → Dynamic Island → Display. On screens without a notch, set minimum and maximum widths and a delay before shrinking. Preview how the island moves out of the way of the menu bar and adjust its speed and delays.
- **Desktop Pet:** two built-in looks; drag across displays. Desktop Pet controls visibility, scale, motion and separate font sizes for the bubble and status · platform line. Add compatible [pet packs](docs/pet-format.en.md) under `~/.islet-pet/pets/`.

General → App access controls the Dock and menu bar icons independently. Hiding Dock keeps the app running. The menu bar icon opens Settings with a click and adjusts to the menu bar's light/dark appearance. With both icons hidden, Settings remains accessible from either floating window.

## Updates and proxy

About & Updates checks once after launch and every 24 hours by default. It prompts before installing. Download & install verifies the updater signature, displays progress and restarts after installation. Download PKG uses the system installer; Check now works even with automatic checks disabled.

Stable is the default channel. Preview also checks stable and selects the newer version. You can cancel while waiting for host replies or device transfers, or while downloading. The updater checks package origin, contents and version; macOS may still require confirmation.

| Update proxy | Usage |
| --- | --- |
| Follow system (default) | Uses system HTTPS proxy and available proxy environment variables. For PAC or system SOCKS-only configurations, choose Manual. |
| Manual | Enter an address such as `127.0.0.1:7897`, `http://127.0.0.1:7897` or `socks5h://127.0.0.1:7897` using your actual port. HTTP, HTTPS, SOCKS5 and SOCKS5H without credentials are supported. Save or Save & check for updates. |
| Direct | Bypasses application-level proxies for update queries and in-app downloads. |

These settings govern release queries, manifests and in-app downloads. Download PKG and release history open your default browser and follow its settings. Hosts, local HTTP and Bluetooth retain their own settings.

![Manual proxy and example version check in About & Updates](docs/assets/en/settings-updates.png)

## AI host integrations (optional)

In Settings → Integrations, choose Detect again and inspect local authentication and preflight details. Select a host, review and trust its hook in the host, then reload. For replies, choose a supported interaction mode. Start a session to verify that events have been received. Generic HTTP / CLI on the same page provides copies of the endpoint, event URL, token, curl example and hook command.

![Integration detection, per-request interaction and Codex load test in dark mode](docs/assets/en/settings-integrations.png)

| Source | Supported requests |
| --- | --- |
| Claude Code | Local one-time approvals and structured questions |
| Codex | Native hooks support one-time approvals. Sessions started by the app-server proxy also support command/file approvals and structured questions; existing desktop sessions cannot be taken over. |
| WorkBuddy Desktop, WorkBuddy Code CLI / CodeBuddy | Approvals and answers when the host supports the required fields |
| Gemini CLI, Antigravity | Pre-tool confirmation; the host retains final permission checks |
| DeepSeek Harness | Questions and approvals via the separately enabled [Host-only plugin](integrations/deepseek-harness/README.en.md) |
| Generic HTTP / CLI | Send events, questions and permission requests through the [local interface](docs/architecture.en.md) |

Permission cards show the tool name and limited context. Verify the action in the host before choosing Allow once or Deny. Accepted requests never automatically allow on timeout, cancellation or invalid answers. See the [integration guide](docs/desktop-guide.en.md) for configuration paths, capabilities and revocation.

## ESP32-P4 companion

Enter pairing mode on a Waveshare ESP32-P4-WIFI6-Touch-LCD-4.3. Scan and connect in Settings → Devices. Enter the system pairing code, then compare and confirm the device verification code on each side. Installing the desktop app never flashes the board.

Protocols v3/v4 distinguish eight sources, support source filters, reply capabilities, error reasons and countdowns. Approve once, select an answer, or continue typing on the computer with existing selections. Task details are hidden when the computer locks. Older v2 connections retain seven counters. The latest board UI has a dark lakeside home and Bluetooth waiting screen.

Device connection offers an offline firmware-update simulation: transfer, pause, resume, verify and confirm activation. Real Bluetooth flashing is not available; board firmware must be built and flashed separately.

[Build and pairing guide](firmware/esp32-p4-companion/README.en.md) · [Device protocol](docs/device-protocol.en.md)

## Local data and development

No account or telemetry. Settings and pet packs live in `~/.islet-pet/`. Hook installation/removal backs up configuration and changes only app-managed entries. HTTP listens only on `127.0.0.1` and writes require a runtime token. Update checks read public release information; sessions, answers and tokens are not uploaded.

The source uses Tauri 2, Rust stable, React, Node.js 22 and pnpm 10. Install Xcode Command Line Tools on macOS, then run from the repository root:

```bash
pnpm install --frozen-lockfile
pnpm --filter @islet-pet/desktop build
pnpm --filter @islet-pet/desktop test
cargo test --workspace --locked
node --test integrations/deepseek-harness/tests/*.test.mjs
pnpm package:macos
```

[Run from source and isolated verification](docs/desktop-guide.en.md#run-from-source) · [Architecture and event protocol](docs/architecture.en.md) · [Release notes](docs/releases/v0.2.4.en.md) · [MIT license](LICENSE)
