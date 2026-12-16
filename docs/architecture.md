# 架构与事件协议

本文说明当前源码的架构和本地 HTTP 接口。已发布版本的安装与兼容性见 [README](../README.md)。

## 组件与数据流

```text
宿主 hook → islet-hook ─┐
                         ├→ 本机 HTTP 入口 → 会话状态机 → Tauri 快照 → 灵动岛 / 桌宠
通用 HTTP 客户端 ────────┘
```

- `apps/desktop` 使用 Tauri 2、Rust 和 React，提供灵动岛、桌宠和设置三个窗口。
- `crates/islet-core` 定义归一化事件和会话状态。会话按 `(host, sessionId)` 区分，当前会话和近期事件保存在内存中。
- `crates/islet-hosts` 检测宿主，按用户选择安装或卸载带应用标记的 hook。缺少宿主不影响应用运行。接入方式见 [README](../README.md#接入-ai-宿主可选)。
- `crates/islet-hook` 将标准输入中的宿主 JSON 转为事件并发到本地 HTTP 入口。它不等待作答、不输出权限决定；转发失败时写本地诊断日志并以状态码 0 退出。

窗口从 Rust 侧读取初始快照，订阅 `islet://snapshot` 接收更新，并以轮询兜底。

## 本地 HTTP 入口

入口仅监听 `127.0.0.1`，默认端口 `47321`。若端口被占用，尝试后续 19 个端口。实际端口和每次启动生成的 token 存在 `~/.islet-pet/runtime/ingress.json`（Unix 权限 `0600`）。可通过 `ISLET_PET_HOME` 指定应用数据目录。

| 接口 | 用途 | 鉴权 |
| --- | --- | --- |
| `GET /v1/health` | 检查应用和协议版本 | 不需要 |
| `POST /v1/events` | 提交归一化事件 | Bearer token |
| `GET /v1/snapshot` | 读取当前会话与待处理事件的快照 | Bearer token |
| `POST /v1/reply` | 通过 `{"eventId":"…","answer":…}` 提交答复 | Bearer token |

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
| `host` | `claude_code`、`codex`、`workbuddy`、`workbuddy_cli`、`antigravity`、`dsh` 或 `generic`（默认） |
| `surface` | `cli`（默认）、`desktop` 或 `ide` |
| `sessionId` | 会话 ID；省略时为 `<host>-default` |
| `title`、`cwd` | 可选的标题与工作目录 |
| `payload` | 可选的事件数据；内容随事件类型变化 |
| `reply` | 可选的答复配置，支持 `blocking` 与 `timeoutMs` |

事件名：`session.started`、`session.ended`、`prompt.submitted`、`activity.started`、`activity.finished`、`permission.requested`、`question.requested`、`progress.updated`、`turn.completed`、`turn.failed`、`notice`、`heartbeat`。

`POST /v1/events` 接受单个对象或最多 64 个对象的数组，请求体上限为 512 KiB。事件按输入顺序处理；字段格式错误会返回 HTTP 422，但此前处理的事件可能已生效。成功时返回 HTTP 202 和 `results` 数组；普通结果的 `status` 为 `accepted`，重复 ID 为 `duplicate`。

### 阻塞式答复

通用 HTTP 调用方可在 `question.requested` 或 `permission.requested` 中设置 `"reply": {"blocking": true, "timeoutMs": 120000}`。该事件会等待答复后再继续处理同一批次的后续事件。应用内作答或调用 `/v1/reply` 后，该条结果的 `status` 为 `answered`，并包含 `answer`。这不会改变原生宿主的权限决定。

HTTP 请求默认最多等待 120 秒，等待时间限制在 1 至 600 秒。未收到答复时，该条结果的 `status` 为 `timeout`。

## 窗口与本地数据

灵动岛和桌宠使用透明置顶窗口；设置使用普通窗口。应用偏好与桌宠位置写入 `~/.islet-pet/settings.json`，改写已有宿主配置前将备份放在 `~/.islet-pet/backups/`。hook 转发诊断写入 `~/.islet-pet/logs/hook.log`。Codex 宠物包只读，见 [宠物包格式](pet-format.md)。
