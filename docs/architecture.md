# 架构与事件协议

**简体中文** · [English](architecture.en.md) · [繁體中文](architecture.zh-TW.md) · [日本語](architecture.ja.md)

本文说明当前源码的架构和本地 HTTP 接口。已发布版本的安装与兼容性见 [README](../README.md)。

## 组件与数据流

```text
宿主 Hook / Codex 代理 ──┐
DeepSeek Harness 插件 ──┼→ 本机 HTTP 入口 → 会话状态机 / 交互记录 → Tauri 快照 → 灵动岛 / 桌宠
通用 HTTP 客户端 ────────┘
```

- `apps/desktop` 使用 Tauri 2、Rust 和 React，提供灵动岛、桌宠和设置三个窗口。
- `crates/islet-core` 定义归一化事件、会话状态和结构化交互记录。会话按 `(host, sessionId)` 区分，当前会话、近期事件和交互记录保存在内存中。
- `crates/islet-hosts` 检测宿主，按用户选择安装或卸载带应用标记的 hook。缺少宿主不影响应用运行。接入方式见 [README](../README.md#接入-ai-宿主可选)。
- `crates/islet-hook` 默认把状态发到 `/v1/events?source=hook`，转发失败时写本地诊断并静默退出。普通事件不携带提示词、问题正文、模型输出、工具参数或结果。显式启用 `--interact` 后，受支持的提问或审批单独走结构化交互。`--codex-app-server` 提供可选的 stdio JSON-RPC 代理。
- `integrations/deepseek-harness` 是可选的 DeepSeek Harness Host-only Cordis 插件。它通过带认证的本机 HTTP 入口提交结构化提问/权限请求，并只发送不含用户文本、模型输出、工具参数和工具结果的状态事件。安装与失败语义见[插件说明](../integrations/deepseek-harness/README.md)。

窗口从 Rust 侧读取初始快照，订阅 `islet://snapshot` 接收更新，并以轮询兜底。

## 本地 HTTP 入口

入口仅监听 `127.0.0.1`，默认端口 `47321`。若端口被占用，尝试后续 19 个端口。实际端口和每次启动生成的 token 存在 `~/.islet-pet/runtime/ingress.json`（Unix 权限 `0600`）。可通过 `ISLET_PET_HOME` 指定应用数据目录。

| 接口 | 用途 | 鉴权 |
| --- | --- | --- |
| `GET /v1/health` | 检查应用和协议版本 | 不需要 |
| `GET /v1/hook-check` | 由 `islet-hook --probe` 检查本机鉴权和协议版本 | Bearer token |
| `POST /v1/events` | 提交归一化事件 | Bearer token |
| `GET /v1/snapshot` | 读取当前会话、待处理事件与交互记录的快照 | Bearer token |
| `POST /v1/reply` | 通过 `{"eventId":"…","answer":…}` 提交答复 | Bearer token |
| `POST /v1/interactions` | 创建一个结构化提问或权限请求；幂等核对见下文 | Bearer token |
| `GET /v1/interactions/{id}` | 读取交互记录（不含已提交的答案） | Bearer token |
| `GET /v1/interactions/{id}/wait` | 等待交互离开 `pending`，或达到 `waitMs` 后返回 `pending` | Bearer token |
| `POST /v1/interactions/{id}/answer` | 提交提问答案或一次性权限决定 | Bearer token |
| `POST /v1/interactions/{id}/cancel` | 取消仍可取消的交互 | Bearer token |
| `POST /v1/interactions/{id}/ack` | 宿主确认已收到/未送达答案 | Bearer token |

发送 JSON 时使用 `Content-Type: application/json`；需鉴权的调用带上 `Authorization: Bearer <token>`。

### 事件格式

```json
{
  "v": 1,
  "id": "demo-completed-1",
  "host": "generic",
  "surface": "cli",
  "sessionId": "demo",
  "kind": "turn.completed",
  "payload": {"message": "任务完成"}
}
```

| 字段 | 含义 |
| --- | --- |
| `kind` | 必填，使用下列点号事件名 |
| `v` | 协议版本 `1`；省略或传 `0` 时使用当前版本 |
| `id` | 事件 ID，可作幂等键；未填写时自动生成 |
| `ts` | Unix 时间戳，毫秒；小于 `10^12` 的正值按秒处理。省略时用接收时间 |
| `host` | `claude_code`、`codex`、`workbuddy`、`workbuddy_cli`、`antigravity`、`gemini`、`dsh` 或 `generic`（默认） |
| `surface` | `cli`（默认）、`desktop` 或 `ide` |
| `sessionId` | 会话 ID；省略时为 `<host>-default` |
| `title`、`cwd` | 可选的标题与工作目录 |
| `payload` | 可选的事件数据；内容随事件类型变化 |
| `reply` | 可选的答复配置，支持 `blocking` 与 `timeoutMs` |

事件名：`session.started`、`session.ended`、`prompt.submitted`、`activity.started`、`activity.finished`、`permission.requested`、`question.requested`、`progress.updated`、`turn.completed`、`turn.failed`、`turn.cancelled`、`notice`、`heartbeat`。

`POST /v1/events` 接受单个对象或最多 64 个对象的数组；入口请求体上限为 2 MiB。事件按输入顺序处理；整批校验通过后才会应用事件，字段格式错误会返回 HTTP 422。成功时返回 HTTP 202 和 `results` 数组；普通结果的 `status` 为 `accepted`，重复 ID 为 `duplicate`。

### 宿主预检和逐次交互

「接入」在后台读取宿主配置，检查格式、写权限、管理条目、禁用开关和可用的版本信息，并用本机 Hook 程序验证带鉴权的入口。手动测试 Codex CLI 时，应用在临时 HOME 和 CODEX_HOME 内运行 `initialize` 和 `hooks/list`。测试不会复制现有配置、登录账户或信任条目。用户配置中的 `hooks.state` 只提供权限提示，当前命令的信任状态由宿主决定。

原生 Hook 使用 `source=hook`，Codex 代理使用 `source=codex-app-server`。创建交互和调用 `/wait` 必须带相同来源。来源标记用于区分通道，所有通道仍需 Bearer 鉴权。应用在接收和交付前核对通道是否启用。设置中撤销时只取消该来源和宿主尚未交付的交互。通用客户端和 DeepSeek Harness 省略来源参数。

| 输入 | 输出及约束 |
| --- | --- |
| Claude Code、WorkBuddy、CodeBuddy 的 `PreToolUse` / `AskUserQuestion` | `hookSpecificOutput.updatedInput` 保留原提问，`answers` 用问题原文作键，多选标签用逗号拼接。仅完整有效的回答可附带 `permissionDecision: allow` |
| 上述宿主及 Codex 的 `PermissionRequest` | `hookSpecificOutput.decision.behavior` 取 `allow` 或 `deny`，不存储权限规则 |
| Gemini CLI `BeforeTool`、Antigravity `PreToolUse` | 返回 `decision: allow` 继续正常检查或 `decision: deny` 拒绝，提问工具交给宿主 |
| Codex `item/commandExecution/requestApproval`、`item/fileChange/requestApproval` | 按 RPC ID 返回 `accept` 或 `decline`，取消时返回 `cancel` |
| Codex `item/tool/requestUserInput` | 按问题 ID 返回 `answers`，私密问题透传原客户端，取消时返回 RPC 错误 |

原生 Hook 的等待期限是 55 秒，配置的执行超时为 65 秒（Gemini CLI 使用 65000 毫秒）。代理的期限为 5 分钟，最多同时接管 32 个请求，按 `serverRequest/resolved` 和 `turn/completed` 撤销相应等待。已接受的请求在失败后不会转给其他作答方。原生 Hook 与代理均要求逐题明确作答，送达确认表示已经写入宿主通道。宿主终止进程或自身超时后的行为由宿主策略决定。

### 阻塞式答复

通用 HTTP 调用方可在 `question.requested` 或 `permission.requested` 中设置 `"reply": {"blocking": true, "timeoutMs": 120000}`。该事件会等待答复后再继续处理同一批次的后续事件。应用内作答或调用 `/v1/reply` 后，该条结果的 `status` 为 `answered`，并包含 `answer`。这不会改变原生宿主的权限决定。

HTTP 请求默认最多等待 120 秒，等待时间限制在 1 至 600 秒。未收到答复时，该条结果的 `status` 为 `timeout`。

这套 `reply.blocking` 是通用事件协议的兼容能力，不是原生宿主的权限决定。DeepSeek Harness 等能够等待的结构化适配器使用下面的交互协议；两种流程并存，互不覆盖。

## 结构化交互：提问与一次性授权

结构化交互用于宿主明确知道自己会等待用户回答的提问或权限请求。Islet Pet 在灵动岛中显示待处理项，记录用户的选择，并由宿主轮询或长轮询取回结果；它不替宿主执行工具，也不替宿主记住权限。

请求体示例（提问）：

```json
{
  "id": "islet-7d1d9b6d-2c2f-4f6e-9c8e-6a8d1e2f3a4b",
  "host": "dsh",
  "sessionId": "session-123",
  "kind": "question",
  "questions": [
    {
      "id": "package-manager",
      "header": "包管理器",
      "question": "使用哪一个？",
      "options": [{"label": "npm"}, {"label": "pnpm"}],
      "multiSelect": false,
      "allowOther": true
    }
  ],
  "expiresInMs": 1800000
}
```

权限请求用 `"kind":"permission"` 和 `"permission":{"toolName":"bash","reason":"运行测试"}`，不带 `questions`。`id` 省略时由应用生成；成功创建返回 HTTP 202 `{ok:true,interaction}`，同 id 且内容一致的重复提交返回 HTTP 200，同 id 不同内容返回 409。`expiresInMs` 默认 30 分钟，服务端限制在 1 秒至 1 小时。提问文本和选项标签按原字符串保存，不去空白、不截断；其余显示字段会去除首尾空白并有长度上限。问题 id 和选项标签必须唯一，数量、正文和自定义文本均有边界；宿主端应先校验，再创建请求。

交互状态为 `pending`、`answered`、`confirmed`、`cancelled`、`expired`、`failed`：

- 新记录为 `pending`。用户提交后为 `answered`；宿主调用 `/ack` 且 `delivered:true` 后为 `confirmed`，`delivered:false` 后为 `failed`。`confirmed` 只表示宿主已收到答案，不表示工具已执行或请求被允许。
- `pending` 或 `answered` 可被取消为 `cancelled`，或到期成为 `expired`。终态记录保留约 15 秒供查询后移除。
- `GET /v1/interactions/{id}/wait?waitMs=…` 默认 `waitMs=0`，最大 25000。它在记录离开 `pending` 时返回 `{ok:true,id,status,answer?}`；超时仍返回 `status:"pending"`，**不把超时当作跳过或空答案**。只有状态为 `answered` 时才带 `answer`。宿主应循环等待，而不是把一次超时当成完成。
- `GET /v1/interactions/{id}` 和快照中的交互记录不包含用户已提交的答案。

提问答案：

```json
{"answers":[{"id":"package-manager","selected":["pnpm"]}]}
```

每个问题必须恰好出现一次，顺序不限；`selected` 中的标签必须与原始选项完全一致且不重复。单选最多选择一个标签，并允许 `selected:[]` 加 `custom` 作为自定义答案；多选可以同时有标签和自定义文本。显式跳过是 `selected:[]` 且没有 `custom`；“没有回答任何问题”不会被自动当成跳过。`custom` 会去除首尾空白，最长 4000 个字符。映射回宿主时使用原问题 id 和原标签。

权限答案只有 `{"decision":"allow-once"}` 或 `{"decision":"reject"}`，两者互斥且不带答案项；没有“始终允许”或“记住选择”。提交接口不匹配的答案返回 422，状态冲突返回 409，已取消或过期返回 410，未知 id 返回 404；相同答案的重复提交幂等。权限请求在等待期间被取消、所属宿主 agent 被销毁，或桥接插件卸载时，调用方应返回 `cancelled` 或让提问失败，绝不返回允许。

其他状态码：`/answer` 成功返回 HTTP 200 `{ok:true,status}`；`/cancel` 无请求体，对可取消状态返回 200，已取消/过期幂等，已确认/失败返回 409；`/ack` 请求体为 `{"delivered":true|false}`，只能把 `answered` 变为 `confirmed` 或 `failed`。鉴权失败统一为 401，校验失败为 422，错误响应形如 `{ok:false,error}`。

每个会话的交互记录和状态保存在内存中；应用重启或记录过期后不能补答。适配器必须遵守以下顺序：确认创建成功后才由自己接管回答；已经接管后不能回退给其他 answerer；收到无效回答或应用失联时 fail closed；取消或卸载时尽力取消记录并放弃结果。请求创建响应丢失时，可用生成 id 的 `GET` 查询是否已经存在，但查询也无法确认时仍存在重复提示的竞态。

## 窗口与本地数据

灵动岛和桌宠使用透明置顶窗口；设置使用普通窗口。应用偏好与桌宠位置写入 `~/.islet-pet/settings.json`，改写已有宿主配置前将备份放在 `~/.islet-pet/backups/`。hook 转发诊断写入 `~/.islet-pet/logs/hook.log`。桌宠包只读存放在应用自己的 `~/.islet-pet/pets/`，见 [宠物包格式](pet-format.md)。
