# Islet Pet · 岛宠

> 在桌面顶部查看 AI 任务状态，让桌宠随任务进度变化。无需安装 AI 宿主即可使用，也能读取本机的 Codex 宠物包。

**当前版本：v0.1.1 预览版 · macOS Apple 芯片（arm64）**

> 说明：结构化提问/一次性授权接口和 DeepSeek Harness 桥接插件是本仓库当前源码的新增能力，尚未包含在现有 v0.1.1 安装包中；使用这些能力需要从源码构建。

[GitHub Releases](https://github.com/DPCau/islet-pet/releases) · [安装说明](#安装-macos-预览版) · [从源码运行](#快速开始macos)

![展开的灵动岛](docs/assets/island-expanded.png)

## 现在能做什么

- **灵动岛**：屏幕顶部居中的状态胶囊。收起时显示宿主、状态与进度；点击展开，展示任务标题、当前活动、进度、最近动态。收到提问或授权请求时自动展开。
- **提问 / 授权卡**：可在岛上选项作答或输入文字。原生 hook 只做提醒，不会替宿主作答或授权；通用 HTTP 客户端和显式安装的 DeepSeek Harness Host-only 插件可等待应用内的答复。
- **桌宠**：内置原创宠物 **Nori**（Canvas 程序化绘制，支持发呆、忙碌、等你、开心、沮丧）；自动读取本机 Codex 宠物包（`~/.codex/pets/*/pet.json` + spritesheet），按状态播放 8 列 × 9/11 行动画。桌宠窗口透明、无边框、置顶，可拖拽并记住位置。
- **设置窗口**：通用（岛/宠开关、减少动态、缩放、顶部偏移、本地入口地址与 token、演示事件）、接入（六类宿主检测 + 复选框）、桌宠图鉴、关于。
- **宿主接入**：提供 Claude Code、Codex、WorkBuddy 桌面、WorkBuddy Code CLI / CodeBuddy、Antigravity 的原生 hook 配置适配器；只增删带 `islet-pet` 标记的条目，写前备份、原子写、保留他人条目与权限。适配器已在临时目录测试，尚未在真实宿主会话中验收。DeepSeek Harness 通过单独安装的 Host-only 插件接入，应用只读检测、不改写其配置。
- **通用入口**：`POST http://127.0.0.1:47321/v1/events`（Bearer token），任何语言 / Agent 都能发送归一化事件；`islet-hook` 小二进制负责把宿主 hook 的 stdin JSON 转发到该入口，失败静默退出 0，不阻塞宿主。需要等待回答或逐次授权的宿主还可使用结构化交互接口 `/v1/interactions`。

| 收起 | 桌宠（内置 Nori） | 通用设置 |
| --- | --- | --- |
| ![收起](docs/assets/island-collapsed.png) | ![Nori](docs/assets/pet-nori.png) | ![通用设置](docs/assets/settings-general.png) |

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

### 不装任何宿主，先看效果

1. 点击灵动岛 → 左下角「设置」→「通用」→ 演示区域，依次点「开始一个任务」「推进到 64%」「向你提问」。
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

脚本用临时应用数据和空宿主目录启动实例，检查端口冲突回退、鉴权、批量事件校验与去重，以及阻塞提问的答复、撤销和超时。它还运行真实的 `islet-hook`：应用未启动时静默退出；应用运行时由 shim 读取实际端口和 token，把两个宿主的模拟事件送进桌面应用，不等待或回传权限决定。可选位置参数依次为桌面程序、shim 路径；默认在桌面程序旁查找 shim。脚本结束后停止隔离实例，不改宿主配置、不输出 token，也不代替窗口交互或真实宿主验收。

## 接入 AI 宿主（可选）

从源码运行时先构建 `islet-hook`；下文的打包命令会把它放在桌面程序旁边。在「设置 → 接入」中勾选已检测到的宿主；取消勾选只移除 `islet-pet` 自己的条目。每次改写现有配置前都会备份原文件到 `~/.islet-pet/backups/`。移动应用前建议先取消勾选，移到新位置后重新勾选，以更新宿主保存的绝对路径。

| 宿主 | 写入位置 | 状态 |
| --- | --- | --- |
| Claude Code（CLI + Desktop） | `~/.claude/settings.json` → `hooks` | 只配置本机的用户级 hook |
| Codex（CLI + 桌面） | `~/.codex/hooks.json` | 不修改 `config.toml` 的 `notify` |
| WorkBuddy 桌面 | `~/.workbuddy/settings.json` | 写入后可能需要在 WorkBuddy hooks 面板确认 / 重载 |
| WorkBuddy Code CLI / CodeBuddy | `~/.codebuddy/settings.json` | Beta，需宿主 v1.16+，外部修改可能需面板审核 |
| Antigravity | `~/.gemini/config/hooks.json` | 使用独立配置格式 |
| DeepSeek Harness | 应用只读检测 `~/.dsh/profiles/*/package.json`；插件安装由 DeepSeek Harness 完成 | 可选的 **Host-only 桥接插件**位于 [`integrations/deepseek-harness`](integrations/deepseek-harness/README.md)，复选框禁用 |
| 通用 HTTP / CLI | 无 | 始终可用 |

**默认是观测 / 提醒模式**：原生 hook 只把状态送进灵动岛，不等待应用内作答，也不替宿主做授权决定。灵动岛上的提问 / 授权卡可以作答并更新本应用内的事件状态，但答案不会回传给这些原生 hook。通用 HTTP 客户端可显式设置 `reply.blocking=true` 来接收答案。

DeepSeek Harness 的提问和逐次授权，只有在你另外安装并启用 Host-only 桥接插件后才会等待 Islet Pet：插件把请求显示在灵动岛，等你逐题填写或选择“允许一次 / 拒绝”后再回传给 DeepSeek Harness；不提供“始终允许”，也不回传其他宿主。请求被取消、插件卸载、应用未运行或回答校验失败时不会自动允许或编造答案，而是交回 DeepSeek Harness 自身处理或让对应工具调用失败。是否执行以 DeepSeek Harness 的后续记录为准。详见[桥接插件说明](integrations/deepseek-harness/README.md)。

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
- DeepSeek Harness 需单独安装并启用 Host-only 桥接插件，应用只读检测、不代写其配置。插件安装命令与配置清单已在隔离的临时 DeepSeek Harness home 中验证；提问/授权与事件映射由 Node 测试和模拟本地入口验证，**尚未在运行中的真实 DeepSeek Harness 会话中完成插件启用、提问或授权回传的端到端验收**；升级宿主后需重新验证。原生 hook 不回传应用内的答复；插件只回传你逐次填写的回答与逐次授权决定。

## 文档

| 文档 | 内容 |
| --- | --- |
| [架构与事件协议](docs/architecture.md) | 组件、数据流、本地 HTTP 接口与事件字段 |
| [Codex 宠物包格式](docs/pet-format.md) | 清单、图集布局、动画帧与读取规则 |
| [v0.1.1 发布说明](docs/releases/v0.1.1.md) | 本次稳定性更新与兼容性说明 |

## 设计原则

1. **独立可用**：不安装任何 AI 宿主也能启动，桌宠可拖拽、灵动岛可交互、事件可手工注入。
2. **按需接入**：每个宿主是一个适配器；未安装的宿主静默跳过，不报错、不弹窗。
3. **非侵入**：只改用户明确授权的宿主配置；只增删自己的带标记条目；原子写入、保留权限、先备份、可一键卸载；应用没运行时 hook 快速退出 0。
4. **不依赖平台特性**：没有刘海就顶部居中；没有 Codex 就用内置原创宠物。
5. **本地优先**：事件只走本机回环地址，token 每次启动轮换（0600）；默认无遥测、无云依赖。

## 许可

本项目以 MIT 许可证发布，详见 [LICENSE](LICENSE)。
