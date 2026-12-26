# 桌面使用與整合指南

[简体中文](desktop-guide.md) · [English](desktop-guide.en.md) · **繁體中文** · [日本語](desktop-guide.ja.md)

[返回首頁](../README.zh-TW.md) · [本機 HTTP 協定](architecture.zh-TW.md) · [伴侶裝置](../firmware/esp32-p4-companion/README.zh-TW.md)

## 視窗和顯示器

關閉「設定」只會隱藏視窗。可從展開的動態島重新開啟，也可按兩下桌面寵物。

### Dock 和選單列入口

在「設定 → 一般 → 語言」選擇跟隨系統（預設）、English、简体中文、繁體中文或日本語。語言選擇會立即同步到桌面應用程式的設定、動態島與桌面寵物，重新啟動後保留。跟隨系統時使用系統首選語言中受支援的語言，皆不支援時使用英語；作業系統首選語言改變後，重新啟動 App 即可讀取新語言。宿主傳送的原文、第三方寵物套件以及實體板端介面不隨 App 語言改變。

在「設定 → 一般 → 應用程式入口」可以分別控制「在 Dock 中顯示圖示」和「在選單列顯示圖示」。關閉 Dock 後應用程式仍會執行，不會退出或隱藏動態島、桌面寵物。選單列圖示開啟後，左鍵圖示會開啟設定。兩個入口都關閉時，仍可從動態島或桌面寵物開啟設定。若兩個浮窗也已關閉，可臨時重新啟動應用程式，macOS 的「重新開啟」事件會把設定視窗帶回來。

![一般設定](assets/zh-TW/settings-general.png)

### 檢查更新、應用程式內安裝和 PKG 回退

「設定 → 關於與更新」預設在啟動後檢查一次，之後每 24 小時檢查一次。檢查只提示新版本，不會未經確認安裝。可以手動點「立即檢查」，也可以在關閉自動檢查後繼續手動檢查。

v0.2.1 起支援應用程式內簽章更新。v0.2.0 和更早版本沒有內建更新公鑰，請先退出舊版，透過 PKG 或 DMG 手動安裝目前版本。PKG 直接安裝到「應用程式」。應用程式採用 ad-hoc 簽章，PKG 無 Apple 安裝程式簽章，均未經公證。下載後核對同名 SHA-256 檔案。初次開啟受阻時，優先為目前檔案選擇「系統設定 → 隱私權與安全性 → 仍要開啟」。

預設穩定版排除草稿和預覽版。預覽版頻道也會接收較新的正式版本。新版本會在「關於」旁標記。點「下載並安裝」後，應用程式下載所選版本，驗證更新套件簽章及其繫結的版本，替換應用程式並請求重新啟動。切換頻道或代理後請重新檢查。

待處理互動、已作答但宿主尚未確認的請求、裝置配對或資料傳輸會推遲安裝。宿主剛發來互動、工作仍有近期活動時也會短暫等待。下載或等待期間可取消。應用程式開始替換後請勿退出。權限不足、網路或簽章驗證失敗時，可以選擇「下載 PKG」或開啟發行記錄獲取 DMG。

更新代理支援跟隨系統、手動 HTTP/HTTPS/SOCKS5/SOCKS5H 和直接連線。版本查詢、清單和更新套件使用同一設定。瀏覽器下載 PKG 和 DMG 時使用瀏覽器自身的代理。

「第一次開啟與系統安全性」顯示目前 Gatekeeper 狀態。高階選項預設摺疊。允許所有來源會影響整臺 Mac，需二次確認和管理員認證。新版 macOS 可能只顯示「任何來源」選項，需要在系統設定中確認。返回後可重新整理狀態，選擇「還原 Gatekeeper」重新啟用保護。受管理的裝置可能限制這項操作。

### 選單列動態島與桌面寵物

macOS 動態島貼在選單列中央。帶瀏海的內建螢幕根據系統報告的螢幕幾何對齊攝影機區域，兩側等寬顯示狀態。指標靠近選單列時，兩翼收回，瀏海向下延伸一行可點選狀態。無瀏海螢幕的圓角膠囊會在指標靠近時整體下移。

在「設定 → 動態島 → 顯示器」可依螢幕選擇游標停留展開或點選展開，並調整瀏海校準和伸出尺寸。預設游標停留 350 毫秒預覽，移開後延遲 300 毫秒收合。直接點選瀏海或狀態行可以開啟並固定詳情，點選預覽內也能固定。所有顯示器共用一個詳情面板。在「設定 → 動態島 → 顯示與互動」可選擇固定展開後的詳情收合方式：點選其他區域（不顯示按鈕）或點選收合按鈕。選擇「閒置時隱藏動態島」後，有工作或提醒時會再次顯示，也可以從顯示器設定開啟詳情。

無瀏海螢幕的膠囊與瀏海下方的狀態列均以單行排列。圖示與狀態靠左，進度或數量靠右，兩端留白相等。空間不足時會縮小圖示，並在空間允許時以 `+N` 顯示其餘平台數量。

- **自動調整寬度**僅適用於無瀏海螢幕。預設寬度為 144–280 點，最小值和最大值均可在 80–480 點之間調整。膠囊以設定的中心向兩側等距展開，內容減少後預設等待 400 毫秒再縮回，可調為 0–3000 毫秒。輪替時預留較寬一組所需的空間。原有的手動寬度會保留，開啟「自動調整寬度」即可切換。
- **選單列避讓**可依顯示器設定靠近後等待（預設 0 毫秒）、離開後等待（200 毫秒）和每次移動時間（240 毫秒）。時間越短，移動越快。無瀏海螢幕也能設定避讓後與選單列的間距（預設 6 點）。按一下「預覽避讓」可在選取的螢幕上試播一次。減少動態效果時移動時間最長為 140 毫秒，關閉動畫時直接就位，等待時間仍然生效。
- 還原自動尺寸會保留計時設定。「重設此顯示器的計時」會重設縮回和避讓計時，保留尺寸設定。

「工作中」與「待處理」同時存在時，動態島預設每 5 秒輪換一次。新請求會先顯示「待處理」。輪換到「工作中」時，橙點提示還有請求，展開詳情會優先顯示待處理內容。各組只顯示本組的平台圖示，同一平台合併為一個圖示。在「設定 → 動態島 → 狀態顯示」可調整輪換間隔、關閉全部圖示或選擇顯示的平台。

展開和收合詳情時，動態島的寬高與圓角連續過渡，狀態文字隨輪廓淡入淡出。帶瀏海的內建螢幕在收合後保留底部圓角。在「設定 → 動態島 → 動畫效果」可選擇輕彈、減弱或關閉，所有顯示器共用此設定。預設跟隨 macOS 的減弱動態效果設定，並在低電量模式下關閉動畫。這兩項可分別關閉。

![動態島設定](assets/zh-TW/settings-island.png)

桌面寵物可以穿過螢幕接縫。鬆手後，它會完整停在指標所在螢幕的可用桌面內。按兩下桌面寵物可開啟設定。在「設定 → 桌面寵物 → 顯示與動態效果」可控制桌面寵物顯隱、大小及減弱動作（同時影響伴侶裝置）。在「設定 → 桌面寵物 → 文字大小」分別調整上方氣泡（10–20 px）和下方「狀態 · 平台」（8–16 px）的字級。拖動滑塊可即時預覽，點選「還原預設字級」會將兩項分別還原為 11 px 和 8 px，不改變桌面寵物大小或位置。

![桌面寵物設定](assets/zh-TW/settings-pet.png)

### 不裝任何宿主，先看效果

1. 按兩下桌面寵物開啟「設定」，在側欄選擇「效果預覽」，依次點「開始一項工作」「推進至 64%」「向你提問」。也可模擬授權、完成和失敗狀態。「重設示範」只清除本機模擬工作階段，真實宿主的工作和待處理請求不受影響。

   ![效果預覽](assets/zh-TW/settings-preview.png)

2. 也可以在終端傳送範例事件。「設定 → 整合 → 通用 HTTP / CLI」提供本機入口、事件位址、權杖、curl 範例及 hook 指令的複製操作。下面的指令透過 uv 讀取執行時權杖。

```bash
RUNTIME="${ISLET_PET_HOME:-$HOME/.islet-pet}/runtime/ingress.json"
TOKEN=$(uv run --no-project python -c 'import json, sys; print(json.load(open(sys.argv[1]))["token"])' "$RUNTIME")
PORT=$(uv run --no-project python -c 'import json, sys; print(json.load(open(sys.argv[1]))["port"])' "$RUNTIME")
curl --noproxy 127.0.0.1 -fsS -X POST "http://127.0.0.1:$PORT/v1/events" \
  -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
  -d '{"kind":"turn.completed","host":"generic","sessionId":"my-agent","payload":{"message":"工作完成"}}'
```

事件型別與欄位見 [架構與事件協定](architecture.zh-TW.md)。訪問 `GET /v1/health` 可檢查執行狀態，無需驗證身分。

## 整合 AI 宿主（可選）

1. 從原始碼執行時先建置 `islet-hook`，放在桌面程式旁。在「設定 → 整合」點「重新偵測」，核對本機驗證身分及各宿主的「預先檢查詳細資訊」。檢查項包含設定的讀取、寫入與格式、Hook 路徑、停用狀態、可讀取的版本提示和最近事件。版本可能來自宿主的歷史記錄。
2. 勾選宿主，預設使用「僅通知」。如需回傳，在「互動模式」選擇逐次核准、作答或工具呼叫前確認。現有設定會先備份到 `~/.islet-pet/backups/`。移動應用程式後可用「更新 Hook」修復路徑。
3. 在宿主的 Hook 面板稽核指令，按宿主要求重新載入。發起一次本機工作階段後重新檢測。「已收到事件」表示本次執行收到了該宿主的訊息，各事件的權限可能不同。應用程式不會代替你信任 Hook。
4. 切回「僅通知」可停止回傳。取消勾選會移除應用程式自己的條目。兩者都會取消該 Hook 通道尚未交付的請求，Codex app-server 有單獨的開關。

| 宿主 | 使用者設定或整合方式 | 逐次互動範圍 |
| --- | --- | --- |
| Claude Code（CLI / Desktop） | `~/.claude/settings.json` | 本機 `PermissionRequest` 核准和 `AskUserQuestion` 作答，遠端 SSH 工作階段需在遠端設定 |
| Codex（CLI / 桌面） | `~/.codex/hooks.json` | `PermissionRequest` 核准。請在 `/hooks` 稽核，應用程式唯讀檢查 `config.toml` |
| WorkBuddy 桌面 | `~/.workbuddy/settings.json` | 核准和作答，需宿主支援 `PermissionRequest` 和 `updatedInput` |
| WorkBuddy Code CLI / CodeBuddy | `~/.codebuddy/settings.json` | Hook 需 v1.16+，核准和作答需支援上述互動欄位 |
| Gemini CLI | `~/.gemini/settings.json` | `BeforeTool` 呼叫前確認，允許後仍由宿主檢查權限 |
| Antigravity | `~/.gemini/config/hooks.json` | `PreToolUse` 呼叫前確認，允許後仍由宿主檢查權限 |
| DeepSeek Harness | 唯讀檢測 `~/.dsh/profiles/*/package.json` | 安裝並啟用 [Host-only 橋接外掛程式](../integrations/deepseek-harness/README.zh-TW.md) 後支援提問和核准 |
| 通用 HTTP / CLI | 本機 `/v1/interactions` | 呼叫方主動建立的提問和核准，相容通用事件的 `reply.blocking` |

原生 Hook 最多等待 55 秒。權限卡只提供工具名和有限的說明，請核對宿主中的操作再選「允許一次」或「拒絕」。原生提問需逐題作答。應用程式離線或明確拒收時由宿主照常處理。應用程式已接收後若超時、取消、失聯或答覆無效，介面卡返回拒絕或取消。宿主若提前終止 Hook 程式，後續行為由宿主決定。工具是否執行以宿主記錄為準。

### Codex CLI 載入檢查與 app-server

「測試 Codex CLI 載入」會在臨時目錄內生成七個測試條目，啟動獨立的 `codex app-server` 並呼叫 `hooks/list`。測試無需登入或發起模型回合。它驗證 CLI 版本和條目識別能力。真實設定的信任記錄與執行狀態仍需在 `/hooks` 核對。

要在支援自定義 stdio 啟動指令的客戶端中處理 Codex 提問，展開「Codex app-server」，開啟「接收指令核准、檔案核准和提問」。複製頁面中的指令作為該客戶端的服務啟動指令，例如 `/path/to/islet-hook --codex-app-server`。客戶端的 PATH 需能找到 `codex`。代理僅覆蓋由它啟動的工作階段，無法接管已經執行的 Codex Desktop。

代理最多等待 5 分鐘，按請求 ID 回傳指令核准、檔案修改核准或結構化作答。私密問題、強制人工檢查、擴大授權範圍和不支援的請求交給原客戶端。關閉開關會取消代理中尚未交付的請求。

### DeepSeek Harness

在倉庫原始碼中找到 [Host-only 橋接外掛程式](../integrations/deepseek-harness/README.zh-TW.md)，按說明安裝到目標 profile 並啟用。桌面應用程式唯讀檢測外掛程式清單，重新載入後請在宿主中確認。目前已用隔離設定和模擬輸入測試，尚未在真實 DeepSeek Harness 工作階段中完成端到端驗收。

## 從原始碼執行

使用 Rust stable、Xcode Command Line Tools、Node.js 22 和 pnpm 10。在專案根目錄執行以下指令。

```bash
# 1. 安裝前端依賴
pnpm install --frozen-lockfile

# 2. 建置 hook 轉發程式（整合宿主時需要，產物在 target/debug/islet-hook）
cargo build -p islet-hook

# 3. 建置前端並執行桌面應用程式（內嵌 dist，無需另起 Vite）
pnpm --filter @islet-pet/desktop build
cargo run -p islet-pet-desktop
```

以下指令以開發模式啟動 Vite，`beforeDevCommand` 使用 `npm run dev`。

```bash
cd apps/desktop && ./node_modules/.bin/tauri dev
```

啟動後預設顯示動態島和桌面寵物。應用程式在本機儲存以下資料。

- `~/.islet-pet/settings.json`（儲存偏好時建立。在 Unix 上權限為 0600）
- `~/.islet-pet/runtime/ingress.json`（0600，含埠、token、pid）
- `~/.islet-pet/logs/hook.log`（僅記錄轉發失敗等本機診斷資訊，不記錄權杖）

> 應用程式使用 `target/debug/islet-pet-desktop` 直接執行時載入的是上一次建置時內嵌的前端產物。改過前端後請重新執行 `build` 與 `cargo build -p islet-pet-desktop`。

### 驗證無宿主執行（macOS）

在已登入的 macOS 圖形工作階段中，可用 Node.js 22 對實際桌面程式執行一輪隔離檢查。

```bash
pnpm --filter @islet-pet/desktop build
cargo build --locked -p islet-pet-desktop -p islet-hook
node scripts/smoke-macos.mjs
```

指令碼用臨時應用程式和宿主目錄啟動獨立桌面程式，驗證埠回退、驗證身分、事件去重、觀測、逐次核准、結構化回答、撤權和取消。它呼叫真實的 `islet-hook`，使用模擬的宿主輸入和 app-server，不安裝真實 Hook。可選引數依次是桌面程式和 Hook 程式的路徑。無圖形工作階段時，可用 `cargo test --workspace --locked` 執行離線單元和整合測試。

### 驗證 hook 轉發（不改任何宿主設定）

在隔離環境中執行應用程式後，可以用下面的範例向轉發程式傳送 Claude Code 風格的事件。

```bash
printf '%s' '{"hook_event_name":"SessionStart","session_id":"manual-1","cwd":"/tmp/demo"}' \
  | ./target/debug/islet-hook --host claude_code
```

## 本機打包

```bash
# 生成 release/ 下的 PKG、DMG 和 SHA-256 檔案，內含 islet-hook
pnpm package:macos

# 需要應用程式內更新套件時，在打包這一步提供金鑰路徑及對應密碼
TAURI_SIGNING_PRIVATE_KEY_PATH="$KEY_PATH" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$KEY_PASSWORD" pnpm package:macos
pnpm release:manifest
bash scripts/verify-macos-release.sh
```

打包指令碼僅支援 Apple 晶片 Mac。它對內建 Hook 和應用程式進行 ad-hoc 簽章，再生成安裝套件和繫結版本的更新簽章。驗證指令碼唯讀掛載 DMG、展開 PKG，並在臨時目錄內執行更新驗籤和替換。簽章金鑰須與應用程式中設定的公鑰匹配。

每個發行標籤都附帶獨立的 `latest.json`。GitHub Actions 的「macOS ARM64 發行」工作流以版本標籤手動觸發，要求設定 `TAURI_SIGNING_PRIVATE_KEY` 和對應的 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。發行預覽版時請選中預覽選項。
