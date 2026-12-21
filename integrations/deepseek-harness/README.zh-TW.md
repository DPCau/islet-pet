# Islet Pet · DeepSeek Harness 橋接外掛程式

[简体中文](README.md) · [English](README.en.md) · **繁體中文** · [日本語](README.ja.md)

[返回首頁](../../README.zh-TW.md)

這是一個可選的 **Host-only** DeepSeek Harness 外掛程式：把 DeepSeek Harness 的提問和逐次工具權限請求顯示在 Islet Pet 裡，再由 DeepSeek Harness 使用你在 Islet Pet 中填寫的回答或做出的決定。

不安裝這個外掛程式時，Islet Pet 仍可獨立執行；DeepSeek Harness 也繼續使用自己的介面和規則。

## 安裝與啟用

需要 DeepSeek Harness `^0.3.0-rc.3`，以及支援互動協定的本版本 Islet Pet。Islet Pet 必須正在執行。

在 Islet Pet 倉庫根目錄執行（把 `<profile>` 換成你實際使用的 DeepSeek Harness profile 名稱）：

```sh
dsh plugin --profile <profile> add ./integrations/deepseek-harness
```

這會由 DeepSeek Harness 的外掛程式管理把本目錄連結到該 profile，並把它記入該 profile 的 bundle 列表。Islet Pet **不會**替你執行安裝、修改 DeepSeek Harness 設定或管理 profile；它只在設定頁唯讀檢測是否出現了 `dsh-islet-pet-bridge`。

隨後重新載入或重新啟動 DeepSeek Harness，並在它的外掛程式頁確認 **Islet Pet · DeepSeek Harness 橋接** 已啟用。更新外掛程式後也要重新載入或重新啟動。解除安裝：

```sh
dsh plugin --profile <profile> remove dsh-islet-pet-bridge
```

如果是透過外掛程式索引安裝的版本，以 DeepSeek Harness 外掛程式頁顯示的安裝與解除安裝操作為準。本倉庫不發行 npm 包，也不包含自動安裝程式。

## 使用行為

### 提問

外掛程式只接管 DeepSeek Harness 中等待使用者作答的普通阻塞式提問。帶有 `wait`、`timeout`（或呼叫方的 `timeoutMs` 定時引數）或 `intent` 的請求會原樣交回 DeepSeek Harness，例如計劃和稽核類互動不由本外掛程式代答。

Islet Pet 會按原題順序顯示問題、選項、單選/多選和自定義文字；每個問題都必須明確選擇或“跳過此題”，空答案不會被當作跳過。外掛程式驗證返回的 id、選項標籤、單選/多選約束和自定義文字後才交給 DeepSeek Harness。格式不匹配的回答會被標記為未送達，並使該工具呼叫失敗，不會用編造的答案或其他答案代替。

### 權限

外掛程式只支援兩類決定：

- **允許一次**：只對本次請求生效，不寫入任何“始終允許”規則；
- **拒絕**。

Islet Pet 收到並確認你的選擇後，外掛程式才向 DeepSeek Harness 返回 `allowed-once` 或 `rejected`。DeepSeek Harness 是否實際執行工具、以及執行結果，以它自己的記錄為準；Islet Pet 中的“已確認”不等於工具已執行。

### 失敗與中止

- Islet Pet 未執行、執行時檔案缺失或權杖無效、請求在到達 Islet Pet 前被明確拒絕，或請求超出支援範圍時，外掛程式呼叫 `next()`，把決定交回 DeepSeek Harness 自己的 answerer/介面。
- 一旦 Islet Pet 接受了某個請求，外掛程式就不再呼叫 `next()`。隨後應用程式失聯、回答驗證失敗、請求過期或投遞失敗時，權限請求返回 `unavailable`，提問丟擲錯誤；不會編造答案、自動允許或自動跳過。
- 請求在等待期間被取消、所屬 agent 被銷燬，或外掛程式被解除安裝時，外掛程式會盡力取消 Islet Pet 中的對應記錄。權限請求返回 `cancelled`，提問丟擲取消錯誤；即使應用程式裡已經出現過“允許一次”，只要請求已經中止，也不會再返回允許。
- 應用程式在收到“允許一次/拒絕”後、確認送達前，若請求被中止，外掛程式會取消該記錄；已確認後無法撤回，但外掛程式仍返回 `cancelled`，不返回允許。

如果建立請求的回應丟失，外掛程式會用同一個生成 id `GET /v1/interactions/<id>` 查詢應用程式是否已經接受；確認接受就繼續等待，不重複詢問。反之，如果請求其實已在應用程式中建立，但查詢也因失聯無法確認，外掛程式會交回宿主的其餘 answerer；這可能造成第二次提示，這是無法從客戶端消除的競態。**只要查詢確認應用程式已接受，就一定不會回退。**

## 狀態觀測與隱私

外掛程式只監聽目前 DeepSeek Harness profile 中正在執行的訊息匯流排和工作階段事件，不讀取工作階段檔案，不傳送歷史記錄。透過認證的 `127.0.0.1` 本機入口傳送：

- 工作階段開始/結束；
- 工作階段開始時的工作目錄（`cwd`，用於在動態島顯示工作位置）；
- 收到真人提交的提示（不包含提示文字）；
- 開始處理、開始/結束工具呼叫（只含經長度限制的工具名；**不包含工具引數和工具結果**）；
- 輪次完成、失敗或中止（不包含模型輸出或原始錯誤文字）；
- 正在等待使用者回答的提問內容與逐次權限請求（工具名和可選的顯示理由；**不包含工具引數**）。

Islet Pet 在記憶體中儲存新互動記錄，預設 30 分鐘過期，過期或被清理後無法再作答；記錄不寫入記錄檔，也不進入 git。提問內容會讓 Islet Pet 知道你在 DeepSeek Harness 中被詢問什麼，請只在你信任的本機環境中使用。

狀態事件是盡力通知：Islet Pet 未執行時直接丟棄，不重試、不補發歷史；記憶體佇列最多保留 64 條，超出時丟棄最舊的狀態事件。提問與權限請求不走這條佇列。

## 限制

- 外掛程式是 Host-only bundle，只作用於安裝它的 DeepSeek Harness profile；不與其他宿主共享回答，也不會把結果發到其他宿主。
- 依賴 DeepSeek Harness `^0.3.0-rc.3` 的 `session/event`、`agent/created`、`agent/disposed`、`approval/request`、`user-questions/request` 介面。升級 DeepSeek Harness 後需要重新驗證；不相容時請求會交回宿主，但舊介面變化可能使提問/權限橋接失效。
- 僅適用於本機 Islet Pet 的互動入口。Islet Pet 不在執行時無法在別處作答，也無法事後補答。
- 不採集完整工作階段、模型輸出、工具引數、工具結果或用量；因此 Islet Pet 不顯示這些內容，也不會提供歷史工作階段回放。
- 已在隔離的臨時 DeepSeek Harness home 中驗證 `dsh plugin --profile <name> add ./integrations/deepseek-harness` 安裝，以及 `--dump-config` 能組合出外掛程式行；沒有在執行中的真實 DeepSeek Harness 工作階段裡驗收外掛程式啟用、提問或授權回傳。自動化行為測試使用一個實現相同本機 HTTP 協定的模擬應用程式。請在正式依賴前自行在隔離 profile 中做一次真實提問和授權驗證。

## 開發與測試

無需安裝第三方依賴，Node.js 22 或更新版本即可：

```sh
node --test integrations/deepseek-harness/tests/*.test.mjs
```

測試覆蓋請求/回答的精確對映、提問和權限的降級與中止、回應丟失後的查詢、確認失敗、事件對映與內容脫敏、佇列上限，以及 Cordis 入口的監聽與清理。測試只使用臨時目錄和隨機埠的迴環模擬服務，不讀取或修改真實 `~/.dsh`、`~/.islet-pet`。

主要檔案：

- `index.js`：Cordis 入口，監聽宿主事件並把生命週期清理交給 `ctx.effect`；
- `bridge.js`：本機 HTTP 客戶端、有界事件佇列和橋接邏輯；
- `cordis.patch.yml`、`package.json`、`locale/`、`icon.svg`：bundle 清單、文案與圖示。
