# Islet Pet · 岛宠

> 在桌面顶部查看 AI 任务状态，让桌宠随任务进度变化。无需安装 AI 宿主即可使用，也能使用自己目录中的兼容桌宠包。

**当前版本：v0.1.1 预览版 · macOS Apple 芯片（arm64）**

> 宿主预检、双向交互、DeepSeek Harness 桥接插件和伴侣设备支持需要从当前源码构建。现有 v0.1.1 安装包未包含这些功能。

[GitHub Releases](https://github.com/DPCau/islet-pet/releases) · [安装说明](#安装-macos-预览版) · [从源码运行](#快速开始macos)

![展开的灵动岛](docs/assets/island-expanded.png)

## 现在能做什么

- **灵动岛**：屏幕顶部居中的状态胶囊。收起时显示平台图标、状态和进度。收到提问或授权请求时显示「待处理」，打开详情后可查看和作答。
- **提问 / 授权卡**：可在岛上选项作答或输入文字。原生 Hook 默认仅提醒。选择逐次交互后，兼容的宿主可以接收你提交的回答或本次授权决定。
- **桌宠**：内置 **iPets-default**（原桌面造型）和 **iPets-round**（原板端圆形造型）；读取自己的[桌宠包目录](docs/pet-format.md)（默认 `~/.islet-pet/pets/`），参考 Codex 宠物包格式实现兼容，不读取、不修改也不依赖 Codex 的目录，按状态播放 8 列 × 9/11 行动画。桌宠窗口透明、无边框、置顶，可拖拽并记住位置。
- **设置窗口**：通用（逐屏灵动岛设置、动效、桌宠、本地入口与演示）、宿主接入、桌宠图鉴、设备连接和关于。
- **宿主接入**：提供 Claude Code、Codex、WorkBuddy 桌面、WorkBuddy Code CLI / CodeBuddy、Gemini CLI、Antigravity 的原生 Hook 配置适配器；只增删带 `islet-pet` 标记的条目，写前备份、原子写、保留他人条目与权限。设置页可检测配置权限、Hook 路径、本地鉴权及事件到达情况。DeepSeek Harness 通过单独安装的 Host-only 插件接入，应用只读检测、不改写其配置。
- **通用入口**：`POST http://127.0.0.1:47321/v1/events`（Bearer token），任何语言 / Agent 都能发送归一化事件；`islet-hook` 小二进制负责把宿主 hook 的 stdin JSON 转发到该入口，仅提醒模式下转发失败会静默退出。需要等待回答或逐次授权的宿主还可使用结构化交互接口 `/v1/interactions`。

| 收起 | 桌宠（iPets-default） | 通用设置 |
| --- | --- | --- |
| ![收起](docs/assets/island-collapsed.png) | ![iPets-default](docs/assets/pet-nori.png) | ![通用设置](docs/assets/settings-general.png) |

## ESP32-P4 伴侣

当前源码支持在 macOS 上连接 Waveshare ESP32-P4 伴侣板。首次连接时在板端进入蓝牙配对，从桌面「设置 → 设备」选择板子，按系统提示输入配对码。之后核对两端的设备确认码并分别确认。板端设置可关闭蓝牙、断开连接、解除信任或调整方向。

- 横屏左侧显示宠物，右侧显示状态和待办入口。竖屏把宠物放在上方。宠物形象跟随桌面选择，断开后回到蓝牙界面。电脑锁屏时保留宠物并隐藏任务信息。
- 新版桌面和固件连接后，主页分别统计八个来源。点来源图标可筛选待办，点「查看待办」可看全部。列表按剩余时间排序，倒计时以电脑的实际截止时间为准。
- 在板子「设置 → 宿主接入」翻页查看接入模式、回写能力和配置提示，点「刷新」重新预检。Hook 和插件的安装、信任与模式修改仍在电脑完成。Codex 的 Hook 和 app-server 分开显示，开启代理开关只对使用代理的会话生效。
- 可回传的请求经过整组确认后提交，文本回答可带着已选内容转到桌面灵动岛。原生提醒可在电脑打开来源应用。仅当适配器报告已交付时才显示「宿主已确认」，工具执行结果以宿主为准。
- 与旧版 v2 设备或桌面连接时继续使用原有七来源统计，Gemini CLI 计入通用，宿主接入页、图标筛选和倒计时需要双端升级。

构建、刷写与验收步骤见[伴侣设备固件说明](firmware/esp32-p4-companion/README.md)。

## 安装 macOS 预览版

1. 在 [GitHub Releases](https://github.com/DPCau/islet-pet/releases) 的 v0.1.1 资源中选择 `Islet-Pet-0.1.1-macOS-arm64.dmg`（仅 Apple 芯片，不支持 Intel Mac）。同目录的 `.sha256` 可用 `shasum -a 256 -c Islet-Pet-0.1.1-macOS-arm64.dmg.sha256` 校验下载。
2. 打开 DMG，把 **Islet Pet** 拖到 **应用程序**，再从应用程序目录启动。无需安装或配置 AI 宿主即可使用。
3. 此预览版**未用 Developer ID 签名，也未公证**。如 macOS 阻止首次启动，请先确认来源和校验值；仅在信任该下载时，前往「系统设置 → 隐私与安全性」选择「仍要打开」。不需要关闭系统安全功能。

首次启动会显示灵动岛与 Nori。想看任务和提问效果，可在「设置 → 通用」中运行内置演示。本次不提供 Windows 或 Linux 下载。

## 快速开始（macOS）

环境：Rust（stable，仅需 Command Line Tools 即可 `cargo run`）、Node.js 22、pnpm 10。首次需要安装前端依赖。

```bash
# 1. 安装前端依赖（任选其一）
pnpm install
# 或：node /path/to/pnpm/bin/pnpm.mjs install

# 2. 构建 hook 转发程序（接入宿主时需要，产物在 target/debug/islet-hook）
cargo build -p islet-hook

# 3. 构建前端并运行桌面应用（内嵌 dist，无需另起 Vite）
pnpm --filter @islet-pet/desktop build
cargo run -p islet-pet-desktop
```

也可以开发模式运行（会启动 Vite，`beforeDevCommand` 使用 `npm run dev`）：

```bash
cd apps/desktop && ./node_modules/.bin/tauri dev
```

启动后默认显示灵动岛和桌宠。应用数据包括：

- `~/.islet-pet/settings.json`（保存偏好时创建；在 Unix 上权限为 0600）
- `~/.islet-pet/runtime/ingress.json`（0600，含端口、token、pid）
- 日志：`~/.islet-pet/logs/hook.log`（仅在 hook 转发失败时写入；若入口返回非 2xx，只记录 HTTP 状态码，不记录响应正文或 token）

> 应用使用 `target/debug/islet-pet-desktop` 直接运行时加载的是上一次构建时内嵌的前端产物；改过前端后请重新执行 `build` 与 `cargo build -p islet-pet-desktop`。

当前源码中，关闭「设置」只会隐藏窗口。可从展开的灵动岛重新打开，也可双击桌宠。若在设置中关掉了两个浮窗，再次点击 macOS 程序坞中的应用图标即可找回设置，不会自动开启浮窗。

### 菜单栏灵动岛与桌宠

当前源码的 macOS 灵动岛贴在菜单栏中央。带刘海的内屏根据系统报告的屏幕几何对齐摄像头区域，两侧等宽显示状态。指针靠近菜单栏时，两翼收回，刘海向下延伸一行可点击状态。无刘海屏的圆角胶囊会在指针靠近时整体下移。

在「设置 → 通用 → 灵动岛 · 显示器」可逐屏选择悬停展开或点击展开，并调整刘海校准和伸出尺寸。默认悬停 350 毫秒预览，移开后延迟 300 毫秒收起。直接点击刘海或状态行可以打开并固定详情，点击预览内也能固定。所有显示器共用一个详情面板。选择「空闲时隐藏灵动岛」后，有任务或提醒时会再次显示，也可以从显示器设置打开详情。

「工作中」与「待处理」同时存在时，灵动岛默认每 5 秒轮换一次。新请求会先显示「待处理」。轮换到「工作中」时，橙点提示还有请求，展开详情会优先显示待处理内容。各组只显示本组的平台图标，同一平台合并为一个图标。在「设置 → 通用 → 灵动岛 · 状态展示」可调整轮换间隔、关闭全部图标或选择显示的平台。

在「设置 → 通用 → 灵动岛动效」可选择轻弹、减弱或关闭，所有显示器共用此设置。默认跟随 macOS 的减弱动态效果设置，并在低电量模式下关闭动画。这两项可分别关闭。

桌宠可以穿过屏幕接缝。松手后，它会完整停在指针所在屏幕的可用桌面内。双击桌宠可打开设置。

### 不装任何宿主，先看效果

1. 双击桌宠打开「设置」，在「通用」的演示区域依次点「开始一个任务」「推进到 64%」「向你提问」。
2. 或在终端手动注入事件（token 从运行时文件读取）：

```bash
RUNTIME="${ISLET_PET_HOME:-$HOME/.islet-pet}/runtime/ingress.json"
TOKEN=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["token"])' "$RUNTIME")
PORT=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["port"])' "$RUNTIME")
curl -fsS -X POST "http://127.0.0.1:$PORT/v1/events" \
  -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"kind":"turn.completed","host":"generic","sessionId":"my-agent","payload":{"message":"任务完成"}}'
```

事件类型与字段见 [架构与事件协议](docs/architecture.md)；健康检查：`GET /v1/health`（免鉴权）。

### 验证无宿主运行（macOS）

在已登录的 macOS 图形会话中，可用 Node.js 22 对实际桌面程序运行一轮隔离检查：

```bash
pnpm --filter @islet-pet/desktop build
cargo build --locked -p islet-pet-desktop -p islet-hook
node scripts/smoke-macos.mjs
```

脚本用临时应用和宿主目录启动独立桌面进程，验证端口回退、鉴权、事件去重、观测、逐次审批、结构化回答、撤权和取消。它调用真实的 `islet-hook`，使用模拟的宿主输入和 app-server，不安装真实 Hook。可选参数依次是桌面程序和 Hook 程序的路径。无图形会话时，可用 `cargo test --workspace --locked` 运行离线单元和集成测试。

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
| DeepSeek Harness | 只读检测 `~/.dsh/profiles/*/package.json` | 安装并启用 [Host-only 桥接插件](integrations/deepseek-harness/README.md) 后支持提问和审批 |
| 通用 HTTP / CLI | 本地 `/v1/interactions` | 调用方主动创建的提问和审批，兼容通用事件的 `reply.blocking` |

原生 Hook 最多等待 55 秒。权限卡只提供工具名和有限的说明，请核对宿主中的操作再选「允许一次」或「拒绝」。原生提问需逐题作答。应用离线或明确拒收时由宿主照常处理。应用已接收后若超时、取消、失联或答复无效，适配器返回拒绝或取消。宿主若提前终止 Hook 进程，后续行为由宿主决定。工具是否执行以宿主记录为准。

### Codex CLI 加载检查与 app-server

「测试 Codex CLI 加载」会在临时目录内生成七个测试条目，启动独立的 `codex app-server` 并调用 `hooks/list`。测试无需登录或发起模型回合。它验证 CLI 版本和条目识别能力。真实配置的信任记录与执行状态仍需在 `/hooks` 核对。

要在支持自定义 stdio 启动命令的客户端中处理 Codex 提问，展开「Codex app-server」，开启「接收命令审批、文件审批和提问」。复制页面中的命令作为该客户端的服务启动命令，例如 `/path/to/islet-hook --codex-app-server`。客户端的 PATH 需能找到 `codex`。代理仅覆盖由它启动的会话，无法接管已经运行的 Codex Desktop。

代理最多等待 5 分钟，按请求 ID 回传命令审批、文件修改审批或结构化作答。私密问题、强制人工检查、扩大授权范围和不支持的请求交给原客户端。关闭开关会取消代理中尚未交付的请求。

### 安装 DeepSeek Harness 桥接插件

当前源码中的插件尚未包含在现有 v0.1.1 安装包里，需要从源码检出安装。Islet Pet 与 DeepSeek Harness 都要运行，且 Islet Pet 需支持 `/v1/interactions`：

```bash
# 在 Islet Pet 仓库根目录执行；把 <profile> 换成你实际使用的 DeepSeek Harness profile
dsh plugin --profile <profile> add ./integrations/deepseek-harness
```

随后重载或重启 DeepSeek Harness，并在其插件页确认 **Islet Pet · DeepSeek Harness 桥接** 已启用。Islet Pet 只读检测插件清单并把状态标为“待宿主确认”，不会代为安装或写入 DeepSeek Harness 配置。卸载用同一 profile 的 `dsh plugin --profile <profile> remove dsh-islet-pet-bridge`。插件当前声明兼容 DeepSeek Harness `^0.3.0-rc.3`，升级后需重新验证。

### 验证 hook 转发（不改任何宿主配置）

应用运行时，把一段 Claude Code 风格的 hook JSON 从 stdin 喂给 shim：

```bash
printf '%s' '{"hook_event_name":"SessionStart","session_id":"manual-1","cwd":"/tmp/demo"}' \
  | ./target/debug/islet-hook --host claude_code
```

## 本机打包

```bash
# 生成 release/ 下的 DMG 和 SHA-256 文件，内含 islet-hook
pnpm package:macos
```

此命令在 macOS 上按本机架构构建 release 版，不调用 Finder 排版脚本。想调试 `.app` 可运行 `pnpm --filter @islet-pet/desktop tauri:build --debug --bundles app --ci --no-sign`。

## 仓库结构

```text
apps/desktop/
  src/                  React 前端（同一入口按 ?view=island|pet|settings 渲染）
    windows/            Island.tsx · Pet.tsx · Settings.tsx
    lib/                api / types / hooks / nori.ts（内置宠物绘制）
  src-tauri/            Tauri 2 后端（命令、窗口、HTTP 入口、宠物扫描、宿主 DTO）
crates/
  islet-core/           归一化事件、会话状态机、提问/授权超时（纯 Rust，单测）
  islet-hosts/          宿主检测与 hook 安装/卸载（标记、备份、原子写、幂等）
  islet-hook/           宿主 hook shim：stdin JSON → 本地 HTTP
integrations/
  deepseek-harness/     可选的 DeepSeek Harness Host-only 桥接插件（Node 22+）
docs/                   架构与事件协议、宠物包格式、发布说明、截图
```

## 已知限制

- v0.1.1 预览版仅提供 Apple 芯片 Mac 安装包，未用 Developer ID 签名或公证；不提供 Intel Mac、Windows 或 Linux 安装包。
- 宿主接入的测试使用隔离配置和模拟 hook 输入。不同宿主版本是否加载 hook、发送哪些事件，以实际行为为准。
- DeepSeek Harness 需单独安装并启用 Host-only 桥接插件，应用只读检测、不代写其配置。插件安装命令与配置清单已在隔离的临时 DeepSeek Harness home 中验证；提问/授权与事件映射由 Node 测试和模拟本地入口验证，**尚未在运行中的真实 DeepSeek Harness 会话中完成插件启用、提问或授权回传的端到端验收**；升级宿主后需重新验证。插件只回传你逐次填写的回答与逐次授权决定。

## 文档

| 文档 | 内容 |
| --- | --- |
| [架构与事件协议](docs/architecture.md) | 组件、数据流、本地 HTTP 接口与事件字段 |
| [兼容桌宠包格式](docs/pet-format.md) | 自用目录、清单、图集布局与读取规则 |
| [v0.1.1 发布说明](docs/releases/v0.1.1.md) | 本次稳定性更新与兼容性说明 |

## 设计原则

1. **独立可用**：不安装任何 AI 宿主也能启动，桌宠可拖拽、灵动岛可交互、事件可手工注入。
2. **按需接入**：每个宿主是一个适配器；未安装的宿主静默跳过，不报错、不弹窗。
3. **非侵入**：只改用户明确授权的宿主配置；只增删自己的带标记条目；原子写入、保留权限、先备份、可一键卸载；应用没运行时 hook 快速退出 0。
4. **不依赖平台特性**：没有刘海就顶部居中；没有 Codex 就用内置原创宠物。
5. **本地优先**：事件只走本机回环地址，token 每次启动轮换（0600）；默认无遥测、无云依赖。

## 许可

本项目以 MIT 许可证发布，详见 [LICENSE](LICENSE)。
