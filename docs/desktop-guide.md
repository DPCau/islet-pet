# 桌面使用与接入指南

**简体中文** · [English](desktop-guide.en.md) · [繁體中文](desktop-guide.zh-TW.md) · [日本語](desktop-guide.ja.md)

[返回首页](../README.md) · [本地 HTTP 协议](architecture.md) · [伴侣设备](../firmware/esp32-p4-companion/README.md)

## 窗口和显示器

关闭「设置」只会隐藏窗口。可从展开的灵动岛重新打开，也可双击桌宠。

### Dock 和菜单栏入口

在「设置 → 通用 → 语言」选择跟随系统（默认）、English、简体中文、繁體中文或日本語。语言选择会立即同步到桌面 App 的设置、灵动岛与桌宠，重启后保留。跟随系统时使用系统首选语言中受支持的语言，均不支持时使用英语；操作系统首选语言改变后，重新启动 App 即可读取新语言。宿主发送的原文、第三方宠物包以及实体板端界面不随 App 语言改变。

在「设置 → 通用 → 应用入口」可以分别控制「在 Dock 中显示图标」和「在菜单栏显示图标」。关闭 Dock 后应用仍会运行，不会退出或隐藏灵动岛、桌宠。菜单栏图标开启后，左键图标会打开设置。两个入口都关闭时，仍可从灵动岛或桌宠打开设置。若两个浮窗也已关闭，可临时重新启动应用，macOS 的「重新打开」事件会把设置窗口带回来。

![通用设置](assets/settings-general.png)

### 检查更新、应用内安装和 PKG 回退

「设置 → 关于与更新」默认在启动后检查一次，之后每 24 小时检查一次。检查只提示新版本，不会未经确认安装。可以手动点「立即检查」，也可以在关闭自动检查后继续手动检查。

v0.2.1 起支持应用内签名更新。v0.2.0 和更早版本没有内置更新公钥，请先退出旧版，通过 PKG 或 DMG 手动安装当前版本。PKG 直接安装到「应用程序」。应用采用 ad-hoc 签名，PKG 无 Apple 安装器签名，均未经公证。下载后核对同名 SHA-256 文件。首次打开受阻时，优先为当前文件选择「系统设置 → 隐私与安全性 → 仍要打开」。

默认稳定版排除草稿和预览版。预览版频道也会接收较新的正式版本。新版本会在「关于」旁标记。点「下载并安装」后，应用下载所选版本，验证更新包签名及其绑定的版本，替换应用并请求重启。切换频道或代理后请重新检查。

待处理交互、已作答但宿主尚未确认的请求、设备配对或数据传输会推迟安装。宿主刚发来交互、任务仍有近期活动时也会短暂等待。下载或等待期间可取消。应用开始替换后请勿退出。权限不足、网络或签名验证失败时，可以选择「下载 PKG」或打开发布记录获取 DMG。

更新代理支持跟随系统、手动 HTTP/HTTPS/SOCKS5/SOCKS5H 和直连。版本查询、清单和更新包使用同一设置。浏览器下载 PKG 和 DMG 时使用浏览器自身的代理。

「首次打开与系统安全」显示当前 Gatekeeper 状态。高级选项默认折叠。允许所有来源会影响整台 Mac，需二次确认和管理员认证。新版 macOS 可能只显示「任何来源」选项，需要在系统设置中确认。返回后可刷新状态，选择「恢复 Gatekeeper」重新启用保护。受管理的设备可能限制这项操作。

### 菜单栏灵动岛与桌宠

macOS 灵动岛贴在菜单栏中央。带刘海的内屏根据系统报告的屏幕几何对齐摄像头区域，两侧等宽显示状态。指针靠近菜单栏时，两翼收回，刘海向下延伸一行可点击状态。无刘海屏的圆角胶囊会在指针靠近时整体下移。

在「设置 → 灵动岛 → 显示器」可逐屏选择悬停展开或点击展开，并调整刘海校准和伸出尺寸。默认悬停 350 毫秒预览，移开后延迟 300 毫秒收起。直接点击刘海或状态行可以打开并固定详情，点击预览内也能固定。所有显示器共用一个详情面板。在「设置 → 灵动岛 → 显示与交互」可选择固定展开后的详情收起方式：点击其他区域（不显示按钮）或点击收起按钮。选择「空闲时隐藏灵动岛」后，有任务或提醒时会再次显示，也可以从显示器设置打开详情。

无刘海屏的胶囊和刘海下方的状态行都按单行排列。图标与状态靠左，进度或数量靠右，两端留白相等。空间不足时会缩小图标，在可容纳时用 `+N` 表示其余平台。

- **自适应宽度**仅适用于无刘海屏。默认宽度范围为 144–280 点，最小值和最大值均可在 80–480 点内调整。胶囊以设定的中心向两侧展开，内容减少后默认等待 400 毫秒再收缩，可调为 0–3000 毫秒。轮换时按较宽的一组预留空间。已有的手动宽度继续生效，打开「自适应宽度」即可切换。
- **菜单栏让位**可逐屏设置靠近后等待（默认 0 毫秒）、离开后等待（200 毫秒）和往返每次的移动时长（240 毫秒）。移动时长越短，速度越快。无刘海屏还可设置让位后与菜单栏的间距（默认 6 点）。点击「预览让位」在所选屏幕上试播一次。减弱动画时移动时长上限为 140 毫秒，关闭动画时直接就位，等待时间仍生效。
- 「恢复自动尺寸」保留各项等待时间和移动时长。「恢复本屏默认计时」会同时重置收缩等待和让位计时，保留尺寸设置。

「工作中」与「待处理」同时存在时，灵动岛默认每 5 秒轮换一次。新请求会先显示「待处理」。轮换到「工作中」时，橙点提示还有请求，展开详情会优先显示待处理内容。各组只显示本组的平台图标，同一平台合并为一个图标。在「设置 → 灵动岛 → 状态展示」可调整轮换间隔、关闭全部图标或选择显示的平台。

展开和收起详情时，灵动岛的宽高与圆角连续过渡，状态文字随轮廓淡入淡出。带刘海的内屏在收起后保留底部圆角。在「设置 → 灵动岛 → 动画效果」可选择轻弹、减弱或关闭，所有显示器共用此设置。默认跟随 macOS 的减弱动态效果设置，并在低电量模式下关闭动画。这两项可分别关闭。

![灵动岛设置](assets/settings-island.png)

桌宠可以穿过屏幕接缝。松手后，它会完整停在指针所在屏幕的可用桌面内。双击桌宠可打开设置。在「设置 → 桌宠 → 显示与动效」可控制桌宠显隐、大小及减弱动作（同时影响伴侣设备）。在「设置 → 桌宠 → 文字大小」分别调整上方气泡（10–20 px）和下方「状态 · 平台」（8–16 px）的字号。拖动滑块可实时预览，点击「恢复默认字号」会将两项分别恢复为 11 px 和 8 px，不改变桌宠大小或位置。

![桌宠设置](assets/settings-pet.png)

### 不装任何宿主，先看效果

1. 双击桌宠打开「设置」，在侧栏选择「效果预览」，依次点「开始一个任务」「推进到 64%」「向你提问」。也可模拟授权、完成和失败状态。「重置演示」只清理本地模拟会话，真实宿主的任务和待处理请求不受影响。

   ![效果预览](assets/settings-preview.png)

2. 也可以在终端发送示例事件。「设置 → 接入 → 通用 HTTP / CLI」提供本地入口、事件地址、令牌、curl 示例及 hook 命令的复制操作。下面的命令通过 uv 读取运行时令牌。

```bash
RUNTIME="${ISLET_PET_HOME:-$HOME/.islet-pet}/runtime/ingress.json"
TOKEN=$(uv run --no-project python -c 'import json, sys; print(json.load(open(sys.argv[1]))["token"])' "$RUNTIME")
PORT=$(uv run --no-project python -c 'import json, sys; print(json.load(open(sys.argv[1]))["port"])' "$RUNTIME")
curl --noproxy 127.0.0.1 -fsS -X POST "http://127.0.0.1:$PORT/v1/events" \
  -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"kind":"turn.completed","host":"generic","sessionId":"my-agent","payload":{"message":"任务完成"}}'
```

事件类型与字段见 [架构与事件协议](architecture.md)。访问 `GET /v1/health` 可检查运行状态，无需鉴权。

## 接入 AI 宿主（可选）

1. 从源码运行时先构建 `islet-hook`，放在桌面程序旁。在「设置 → 接入」点「重新检测」，核对本地鉴权及各宿主的「预检详情」。检查项包含配置的读取、写入与格式、Hook 路径、禁用状态、可读取的版本提示和最近事件。版本可能来自宿主的历史记录。
2. 勾选宿主，默认使用「仅提醒」。如需回写，在「交互模式」选择逐次审批、作答或工具调用前确认。现有配置会先备份到 `~/.islet-pet/backups/`。移动应用后可用「更新 Hook」修复路径。
3. 在宿主的 Hook 面板审核命令，按宿主要求重载。发起一次本地会话后重新检测。「已收到事件」表示本次运行收到了该宿主的消息，各事件的权限可能不同。应用不会代替你信任 Hook。
4. 切回「仅提醒」可停止回写。取消勾选会移除应用自己的条目。两者都会取消该 Hook 通道尚未交付的请求，Codex app-server 有单独的开关。

| 宿主 | 用户配置或接入方式 | 逐次交互范围 |
| --- | --- | --- |
| Claude Code（CLI / Desktop） | `~/.claude/settings.json` | 本地 `PermissionRequest` 审批和 `AskUserQuestion` 作答，远程 SSH 会话需在远端配置 |
| Codex（CLI / 桌面） | `~/.codex/hooks.json` | `PermissionRequest` 审批。请在 `/hooks` 审核，应用只读检查 `config.toml` |
| WorkBuddy 桌面 | `~/.workbuddy/settings.json` | 审批和作答，需宿主支持 `PermissionRequest` 和 `updatedInput` |
| WorkBuddy Code CLI / CodeBuddy | `~/.codebuddy/settings.json` | Hook 需 v1.16+，审批和作答需支持上述交互字段 |
| Gemini CLI | `~/.gemini/settings.json` | `BeforeTool` 调用前确认，允许后仍由宿主检查权限 |
| Antigravity | `~/.gemini/config/hooks.json` | `PreToolUse` 调用前确认，允许后仍由宿主检查权限 |
| DeepSeek Harness | 只读检测 `~/.dsh/profiles/*/package.json` | 安装并启用 [Host-only 桥接插件](../integrations/deepseek-harness/README.md) 后支持提问和审批 |
| 通用 HTTP / CLI | 本地 `/v1/interactions` | 调用方主动创建的提问和审批，兼容通用事件的 `reply.blocking` |

原生 Hook 最多等待 55 秒。权限卡只提供工具名和有限的说明，请核对宿主中的操作再选「允许一次」或「拒绝」。原生提问需逐题作答。应用离线或明确拒收时由宿主照常处理。应用已接收后若超时、取消、失联或答复无效，适配器返回拒绝或取消。宿主若提前终止 Hook 进程，后续行为由宿主决定。工具是否执行以宿主记录为准。

### Codex CLI 加载检查与 app-server

「测试 Codex CLI 加载」会在临时目录内生成七个测试条目，启动独立的 `codex app-server` 并调用 `hooks/list`。测试无需登录或发起模型回合。它验证 CLI 版本和条目识别能力。真实配置的信任记录与执行状态仍需在 `/hooks` 核对。

要在支持自定义 stdio 启动命令的客户端中处理 Codex 提问，展开「Codex app-server」，开启「接收命令审批、文件审批和提问」。复制页面中的命令作为该客户端的服务启动命令，例如 `/path/to/islet-hook --codex-app-server`。客户端的 PATH 需能找到 `codex`。代理仅覆盖由它启动的会话，无法接管已经运行的 Codex Desktop。

代理最多等待 5 分钟，按请求 ID 回传命令审批、文件修改审批或结构化作答。私密问题、强制人工检查、扩大授权范围和不支持的请求交给原客户端。关闭开关会取消代理中尚未交付的请求。

### DeepSeek Harness

在仓库源码中找到 [Host-only 桥接插件](../integrations/deepseek-harness/README.md)，按说明安装到目标 profile 并启用。桌面应用只读检测插件清单，重载后请在宿主中确认。当前已用隔离配置和模拟输入测试，尚未在真实 DeepSeek Harness 会话中完成端到端验收。

## 从源码运行

使用 Rust stable、Xcode Command Line Tools、Node.js 22 和 pnpm 10。在项目根目录执行以下命令。

```bash
# 1. 安装前端依赖
pnpm install --frozen-lockfile

# 2. 构建 hook 转发程序（接入宿主时需要，产物在 target/debug/islet-hook）
cargo build -p islet-hook

# 3. 构建前端并运行桌面应用（内嵌 dist，无需另起 Vite）
pnpm --filter @islet-pet/desktop build
cargo run -p islet-pet-desktop
```

以下命令以开发模式启动 Vite，`beforeDevCommand` 使用 `npm run dev`。

```bash
cd apps/desktop && ./node_modules/.bin/tauri dev
```

启动后默认显示灵动岛和桌宠。应用在本机保存以下数据。

- `~/.islet-pet/settings.json`（保存偏好时创建。在 Unix 上权限为 0600）
- `~/.islet-pet/runtime/ingress.json`（0600，含端口、token、pid）
- `~/.islet-pet/logs/hook.log`（仅记录转发失败等本地诊断信息，不记录令牌）

> 应用使用 `target/debug/islet-pet-desktop` 直接运行时加载的是上一次构建时内嵌的前端产物。改过前端后请重新执行 `build` 与 `cargo build -p islet-pet-desktop`。

### 验证无宿主运行（macOS）

在已登录的 macOS 图形会话中，可用 Node.js 22 对实际桌面程序运行一轮隔离检查。

```bash
pnpm --filter @islet-pet/desktop build
cargo build --locked -p islet-pet-desktop -p islet-hook
node scripts/smoke-macos.mjs
```

脚本用临时应用和宿主目录启动独立桌面进程，验证端口回退、鉴权、事件去重、观测、逐次审批、结构化回答、撤权和取消。它调用真实的 `islet-hook`，使用模拟的宿主输入和 app-server，不安装真实 Hook。可选参数依次是桌面程序和 Hook 程序的路径。无图形会话时，可用 `cargo test --workspace --locked` 运行离线单元和集成测试。

### 验证 hook 转发（不改任何宿主配置）

在隔离环境中运行应用后，可以用下面的示例向转发程序发送 Claude Code 风格的事件。

```bash
printf '%s' '{"hook_event_name":"SessionStart","session_id":"manual-1","cwd":"/tmp/demo"}' \
  | ./target/debug/islet-hook --host claude_code
```

## 本机打包

```bash
# 生成 release/ 下的 PKG、DMG 和 SHA-256 文件，内含 islet-hook
pnpm package:macos

# 需要应用内更新包时，在打包这一步提供密钥路径及对应密码
TAURI_SIGNING_PRIVATE_KEY_PATH="$KEY_PATH" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$KEY_PASSWORD" pnpm package:macos
pnpm release:manifest
bash scripts/verify-macos-release.sh
```

打包脚本仅支持 Apple 芯片 Mac。它对内置 Hook 和应用进行 ad-hoc 签名，再生成安装包和绑定版本的更新签名。验证脚本只读挂载 DMG、展开 PKG，并在临时目录内执行更新验签和替换。签名密钥须与应用中配置的公钥匹配。

每个发布标签都附带独立的 `latest.json`。GitHub Actions 的「macOS ARM64 发布」工作流以版本标签手动触发，要求配置 `TAURI_SIGNING_PRIVATE_KEY` 和对应的 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。发布预览版时请选中预览选项。
