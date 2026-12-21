# 架構與事件協定

[简体中文](architecture.md) · [English](architecture.en.md) · **繁體中文** · [日本語](architecture.ja.md)

本文說明目前原始碼的架構和本機 HTTP 介面。已發行版本的安裝與相容性見 [README](../README.zh-TW.md)。

## 元件與資料流

```text
宿主 Hook / Codex 代理 ──┐
DeepSeek Harness 外掛程式 ──┼→ 本機 HTTP 入口 → 工作階段狀態機 / 互動記錄 → Tauri 快照 → 動態島 / 桌面寵物
通用 HTTP 客戶端 ────────┘
```

- `apps/desktop` 使用 Tauri 2、Rust 和 React，提供動態島、桌面寵物和設定三個視窗。
- `crates/islet-core` 定義歸一化事件、工作階段狀態和結構化互動記錄。工作階段按 `(host, sessionId)` 區分，目前工作階段、近期事件和互動記錄儲存在記憶體中。
- `crates/islet-hosts` 檢測宿主，按使用者選擇安裝或解除安裝帶應用程式標記的 hook。缺少宿主不影回應用執行。整合方式見 [README](../README.zh-TW.md#整合-ai-宿主可選)。
- `crates/islet-hook` 預設把狀態發到 `/v1/events?source=hook`，轉發失敗時寫本機診斷並靜默退出。普通事件不攜帶提示詞、問題正文、模型輸出、工具引數或結果。明確啟用 `--interact` 後，受支援的提問或核准單獨走結構化互動。`--codex-app-server` 提供可選的 stdio JSON-RPC 代理。
- `integrations/deepseek-harness` 是可選的 DeepSeek Harness Host-only Cordis 外掛程式。它透過帶認證的本機 HTTP 入口提交結構化提問/權限請求，並只傳送不含使用者文字、模型輸出、工具引數和工具結果的狀態事件。安裝與失敗語義見[外掛程式說明](../integrations/deepseek-harness/README.zh-TW.md)。

視窗從 Rust 側讀取初始快照，訂閱 `islet://snapshot` 接收更新，並以輪詢兜底。

## 本機 HTTP 入口

入口僅監聽 `127.0.0.1`，預設埠 `47321`。若埠被佔用，嘗試後續 19 個埠。實際埠和每次啟動生成的 token 存在 `~/.islet-pet/runtime/ingress.json`（Unix 權限 `0600`）。可透過 `ISLET_PET_HOME` 指定應用程式資料目錄。

| 介面 | 用途 | 驗證身分 |
| --- | --- | --- |
| `GET /v1/health` | 檢查應用程式和協定版本 | 不需要 |
| `GET /v1/hook-check` | 由 `islet-hook --probe` 檢查本機驗證身分和協定版本 | Bearer token |
| `POST /v1/events` | 提交歸一化事件 | Bearer token |
| `GET /v1/snapshot` | 讀取目前工作階段、待處理事件與互動記錄的快照 | Bearer token |
| `POST /v1/reply` | 透過 `{"eventId":"…","answer":…}` 提交答覆 | Bearer token |
| `POST /v1/interactions` | 建立一個結構化提問或權限請求；冪等核對見下文 | Bearer token |
| `GET /v1/interactions/{id}` | 讀取互動記錄（不含已提交的答案） | Bearer token |
| `GET /v1/interactions/{id}/wait` | 等待互動離開 `pending`，或達到 `waitMs` 後返回 `pending` | Bearer token |
| `POST /v1/interactions/{id}/answer` | 提交提問答案或一次性權限決定 | Bearer token |
| `POST /v1/interactions/{id}/cancel` | 取消仍可取消的互動 | Bearer token |
| `POST /v1/interactions/{id}/ack` | 宿主確認已收到/未送達答案 | Bearer token |

傳送 JSON 時使用 `Content-Type: application/json`；需驗證身分的呼叫帶上 `Authorization: Bearer <token>`。

### 事件格式

```json
{
  "v": 1,
  "id": "demo-completed-1",
  "host": "generic",
  "surface": "cli",
  "sessionId": "demo",
  "kind": "turn.completed",
  "payload": {"message": "工作完成"}
}
```

| 欄位 | 含義 |
| --- | --- |
| `kind` | 必填，使用下列點號事件名 |
| `v` | 協定版本 `1`；省略或傳 `0` 時使用目前版本 |
| `id` | 事件 ID，可作冪等鍵；未填寫時自動生成 |
| `ts` | Unix 時間戳，毫秒；小於 `10^12` 的正值按秒處理。省略時用接收時間 |
| `host` | `claude_code`、`codex`、`workbuddy`、`workbuddy_cli`、`antigravity`、`gemini`、`dsh` 或 `generic`（預設） |
| `surface` | `cli`（預設）、`desktop` 或 `ide` |
| `sessionId` | 工作階段 ID；省略時為 `<host>-default` |
| `title`、`cwd` | 可選的標題與工作目錄 |
| `payload` | 可選的事件資料；內容隨事件型別變化 |
| `reply` | 可選的答覆設定，支援 `blocking` 與 `timeoutMs` |

事件名：`session.started`、`session.ended`、`prompt.submitted`、`activity.started`、`activity.finished`、`permission.requested`、`question.requested`、`progress.updated`、`turn.completed`、`turn.failed`、`turn.cancelled`、`notice`、`heartbeat`。

`POST /v1/events` 接受單個物件或最多 64 個物件的陣列；入口請求體上限為 2 MiB。事件按輸入順序處理；整批驗證透過後才會套用事件，欄位格式錯誤會返回 HTTP 422。成功時返回 HTTP 202 和 `results` 陣列；普通結果的 `status` 為 `accepted`，重複 ID 為 `duplicate`。

### 宿主事前檢查和逐次互動

「整合」在後臺讀取宿主設定，檢查格式、寫權限、管理條目、停用開關和可用的版本資訊，並用本機 Hook 程式驗證帶驗證身分的入口。手動測試 Codex CLI 時，應用程式在臨時 HOME 和 CODEX_HOME 內執行 `initialize` 和 `hooks/list`。測試不會複製現有設定、登入賬戶或信任條目。使用者設定中的 `hooks.state` 只提供權限提示，目前指令的信任狀態由宿主決定。

原生 Hook 使用 `source=hook`，Codex 代理使用 `source=codex-app-server`。建立互動和呼叫 `/wait` 必須帶相同來源。來源標記用於區分通道，所有通道仍需 Bearer 驗證身分。應用程式在接收和交付前核對通道是否啟用。設定中撤銷時只取消該來源和宿主尚未交付的互動。通用客戶端和 DeepSeek Harness 省略來源引數。

| 輸入 | 輸出及約束 |
| --- | --- |
| Claude Code、WorkBuddy、CodeBuddy 的 `PreToolUse` / `AskUserQuestion` | `hookSpecificOutput.updatedInput` 保留原提問，`answers` 用問題原文作鍵，多選標籤用逗號拼接。僅完整有效的回答可附帶 `permissionDecision: allow` |
| 上述宿主及 Codex 的 `PermissionRequest` | `hookSpecificOutput.decision.behavior` 取 `allow` 或 `deny`，不儲存權限規則 |
| Gemini CLI `BeforeTool`、Antigravity `PreToolUse` | 返回 `decision: allow` 繼續正常檢查或 `decision: deny` 拒絕，提問工具交給宿主 |
| Codex `item/commandExecution/requestApproval`、`item/fileChange/requestApproval` | 按 RPC ID 返回 `accept` 或 `decline`，取消時返回 `cancel` |
| Codex `item/tool/requestUserInput` | 按問題 ID 返回 `answers`，私密問題透傳原客戶端，取消時返回 RPC 錯誤 |

原生 Hook 的等待期限是 55 秒，設定的執行超時為 65 秒（Gemini CLI 使用 65000 毫秒）。代理的期限為 5 分鐘，最多同時接管 32 個請求，按 `serverRequest/resolved` 和 `turn/completed` 撤銷相應等待。已接受的請求在失敗後不會轉給其他作答方。原生 Hook 與代理均要求逐題明確作答，送達確認表示已經寫入宿主通道。宿主終止程式或自身超時後的行為由宿主策略決定。

### 阻塞式答覆

通用 HTTP 呼叫方可在 `question.requested` 或 `permission.requested` 中設定 `"reply": {"blocking": true, "timeoutMs": 120000}`。該事件會等待答覆後再繼續處理同一批次的後續事件。應用程式內作答或呼叫 `/v1/reply` 後，該條結果的 `status` 為 `answered`，幷包含 `answer`。這不會改變原生宿主的權限決定。

HTTP 請求預設最多等待 120 秒，等待時間限制在 1 至 600 秒。未收到答覆時，該條結果的 `status` 為 `timeout`。

這套 `reply.blocking` 是通用事件協定的相容能力，不是原生宿主的權限決定。DeepSeek Harness 等能夠等待的結構化介面卡使用下面的互動協定；兩種流程並存，互不覆蓋。

## 結構化互動：提問與一次性授權

結構化互動用於宿主明確知道自己會等待使用者回答的提問或權限請求。Islet Pet 在動態島中顯示待處理項，記錄使用者的選擇，並由宿主輪詢或長輪詢取回結果；它不替宿主執行工具，也不替宿主記住權限。

請求體範例（提問）：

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
      "question": "使用哪一個？",
      "options": [{"label": "npm"}, {"label": "pnpm"}],
      "multiSelect": false,
      "allowOther": true
    }
  ],
  "expiresInMs": 1800000
}
```

權限請求用 `"kind":"permission"` 和 `"permission":{"toolName":"bash","reason":"运行测试"}`，不帶 `questions`。`id` 省略時由應用程式生成；成功建立返回 HTTP 202 `{ok:true,interaction}`，同 id 且內容一致的重複提交返回 HTTP 200，同 id 不同內容返回 409。`expiresInMs` 預設 30 分鐘，服務端限制在 1 秒至 1 小時。提問文字和選項標籤按原字串儲存，不去空白、不截斷；其餘顯示欄位會去除首尾空白並有長度上限。問題 id 和選項標籤必須唯一，數量、正文和自定義文字均有邊界；宿主端應先驗證，再建立請求。

互動狀態為 `pending`、`answered`、`confirmed`、`cancelled`、`expired`、`failed`：

- 新記錄為 `pending`。使用者提交後為 `answered`；宿主呼叫 `/ack` 且 `delivered:true` 後為 `confirmed`，`delivered:false` 後為 `failed`。`confirmed` 只表示宿主已收到答案，不表示工具已執行或請求被允許。
- `pending` 或 `answered` 可被取消為 `cancelled`，或到期成為 `expired`。終態記錄保留約 15 秒供查詢後移除。
- `GET /v1/interactions/{id}/wait?waitMs=…` 預設 `waitMs=0`，最大 25000。它在記錄離開 `pending` 時返回 `{ok:true,id,status,answer?}`；超時仍返回 `status:"pending"`，**不把超時當作跳過或空答案**。只有狀態為 `answered` 時才帶 `answer`。宿主應迴圈等待，而不是把一次超時當成完成。
- `GET /v1/interactions/{id}` 和快照中的互動記錄不包含使用者已提交的答案。

提問答案：

```json
{"answers":[{"id":"package-manager","selected":["pnpm"]}]}
```

每個問題必須恰好出現一次，順序不限；`selected` 中的標籤必須與原始選項完全一致且不重複。單選最多選擇一個標籤，並允許 `selected:[]` 加 `custom` 作為自定義答案；多選可以同時有標籤和自定義文字。明確跳過是 `selected:[]` 且沒有 `custom`；“沒有回答任何問題”不會被自動當成跳過。`custom` 會去除首尾空白，最長 4000 個字元。對映回宿主時使用原問題 id 和原標籤。

權限答案只有 `{"decision":"allow-once"}` 或 `{"decision":"reject"}`，兩者互斥且不帶答案項；沒有“始終允許”或“記住選擇”。提交介面不匹配的答案返回 422，狀態衝突返回 409，已取消或過期返回 410，未知 id 返回 404；相同答案的重複提交冪等。權限請求在等待期間被取消、所屬宿主 agent 被銷燬，或橋接外掛程式解除安裝時，呼叫方應返回 `cancelled` 或讓提問失敗，絕不返回允許。

其他狀態碼：`/answer` 成功返回 HTTP 200 `{ok:true,status}`；`/cancel` 無請求體，對可取消狀態返回 200，已取消/過期冪等，已確認/失敗返回 409；`/ack` 請求體為 `{"delivered":true|false}`，只能把 `answered` 變為 `confirmed` 或 `failed`。驗證身分失敗統一為 401，驗證失敗為 422，錯誤回應形如 `{ok:false,error}`。

每個工作階段的互動記錄和狀態儲存在記憶體中；應用程式重新啟動或記錄過期後不能補答。介面卡必須遵守以下順序：確認建立成功後才由自己接管回答；已經接管後不能回退給其他 answerer；收到無效回答或應用程式失聯時 fail closed；取消或解除安裝時盡力取消記錄並放棄結果。請求建立回應丟失時，可用生成 id 的 `GET` 查詢是否已經存在，但查詢也無法確認時仍存在重複提示的競態。

## 視窗與本機資料

動態島和桌面寵物使用透明置頂視窗；設定使用普通視窗。應用程式偏好與桌面寵物位置寫入 `~/.islet-pet/settings.json`，改寫已有宿主設定前將備份放在 `~/.islet-pet/backups/`。hook 轉發診斷寫入 `~/.islet-pet/logs/hook.log`。寵物套件唯讀存放在應用程式自己的 `~/.islet-pet/pets/`，見 [寵物套件格式](pet-format.zh-TW.md)。
