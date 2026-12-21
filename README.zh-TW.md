# Islet Pet · 島寵

[简体中文](README.md) · [English](README.en.md) · **繁體中文** · [日本語](README.ja.md)

在 Mac 頂部看 AI 工作進度。需要你選方案或確認權限時，展開動態島就能處理。桌面寵物會跟著工作階段狀態變化，也可以單獨使用。

**[下載最新正式版 macOS ARM64 PKG / DMG 與 SHA-256 驗證檔案](https://github.com/DPCau/islet-pet/releases/latest)** · [全部發行記錄](https://github.com/DPCau/islet-pet/releases)

本文說明目前原始碼的介面與功能；實際已發行版本以下載頁及對應發行說明為準。

僅適用於 Apple 晶片 Mac。應用程式使用 ad-hoc 簽章，PKG 沒有 Apple 安裝程式簽章，兩者均未公證。請先[核對下載檔案](#安裝和首次使用)。

<p align="center">
  <img src="docs/assets/zh-TW/island-collapsed.png" alt="收合的動態島顯示兩個來源的待辦" width="180">
</p>

| Codex 提問 | Claude Code 請求授權 |
| :---: | :---: |
| <img src="docs/assets/zh-TW/island-expanded.png" width="390" alt="在動態島選擇回答或輸入文字"> | <img src="docs/assets/zh-TW/island-permission.png" width="390" alt="核對工具名和說明後允許一次或拒絕"> |

原生 Hook 預設僅通知。上圖的 Codex 提問來自 [app-server 整合](docs/desktop-guide.zh-TW.md#codex-cli-載入檢查與-app-server)，Claude Code 的核准需要啟用逐次互動。本文圖片來自新版介面的無介面渲染，使用範例工作階段與設定。Mac 選單列的收合樣式會隨螢幕和瀏海變化。

## 安裝和首次使用

**從 v0.2.1 或更新版本升級**時，可以直接在應用程式的「關於與更新」中下載安裝。v0.2.0 或更早版本沒有內建更新公鑰，請先退出舊版，再透過 PKG 或 DMG 手動安裝目前版本。

1. 將 PKG 和驗證檔案下載到同一目錄，在該目錄執行（以下以 v0.2.3 為例，請替換為下載版本的實際檔名） `shasum -a 256 -c Islet-Pet-0.2.3-macOS-arm64.pkg.sha256`，確認輸出為 `OK`。
2. 按兩下 PKG，按系統安裝程式提示完成安裝，應用程式會直接放入「應用程式」，無需拖動 DMG。DMG 仍可作為備用還原管道。
3. 若系統攔截，核對檔案來源後，在「系統設定 → 隱私權與安全性」為剛才開啟的檔案選擇「仍要開啟」，按系統提示認證。建議保留整部 Mac保護。
4. 按兩下桌面寵物開啟設定。在側欄選擇「效果預覽」，依次點「開始一項工作」「推進至 64%」「向你提問」，無需安裝 AI 工具。「重設示範」只清除本機模擬工作階段。

| 看進度 | 等你回答 |
| :---: | :---: |
| <img src="docs/assets/zh-TW/island-progress.png" width="400" alt="工作進度條與最近動態"> | <img src="docs/assets/zh-TW/pet-nori.png" width="220" alt="等待回答的內建桌面寵物"> |

## 外觀和視窗

在「設定 → 一般 → 語言」選擇跟隨系統（預設）、English、简体中文、繁體中文或日本語。語言選擇會立即同步到桌面應用程式的設定、動態島與桌面寵物，重新啟動後保留。跟隨系統時使用系統首選語言中受支援的語言，皆不支援時使用英語；作業系統首選語言改變後，重新啟動 App 即可讀取新語言。宿主傳送的原文、第三方寵物套件以及實體板端介面不隨 App 語言改變。

在「設定 → 一般」選擇**自動、淺色、深色**。預設跟隨系統，切換立即生效。動態島保留黑色底，橙色提示待辦，藍色表示工作進度。

![一般設定：語言、外觀與應用程式入口](docs/assets/zh-TW/settings-general.png)

- **動態島**支援依螢幕開關、游標停留預覽或點選展開。macOS 版可在「設定 → 動態島 → 顯示與互動」選擇詳情收合方式：預設點選其他區域收合（不顯示收合按鈕），或僅點選收合按鈕收合。游標停留預覽時移開滑鼠仍會自動收合，點選詳情內即可固定展開。展開與收合連續改變寬高和圓角，忙碌和待辦狀態淡出淡入。可以隱藏空閒狀態，調整圖示、動態效果和瀏海位置。
- **桌面寵物**內建兩種造型，拖動即可跨螢幕。在「設定 → 桌面寵物」可控制顯示、大小和動態效果，並分別調整氣泡文字和「狀態 · 平台」的字級。把相容的[寵物套件](docs/pet-format.zh-TW.md)放入 `~/.islet-pet/pets/` 即可新增夥伴。

在「設定 → 一般 → 應用程式入口」可以分別控制 Dock 和選單列圖示。關閉 Dock 後應用程式仍會執行，開啟選單列圖示即可從選單列左鍵開啟設定。兩個入口都關閉時，仍可從動態島或桌面寵物進入設定。選單列圖示使用單色模板資源，會跟隨 macOS 的淺色或深色選單列顯示。

## 檢查更新和代理

開啟「設定 → 關於與更新」，應用程式預設在啟動後檢查一次，之後每 24 小時檢查一次。發現新版本只會提示，不會繞過確認自動安裝。點「下載並安裝」會驗證 updater 簽章、顯示進度並在安裝完成後重新啟動。也可以點「下載 PKG」走系統安裝程式，或使用「立即檢查」手動觸發。關閉自動檢查後，手動檢查仍可用。

預設只接收穩定版。預覽版頻道會同時檢查兩個頻道，選擇其中較新的版本。等待宿主回傳、裝置傳輸或下載期間可以取消更新。應用程式內更新會核對包的來源、內容和版本，macOS 仍可能要求單獨確認。

| 更新代理 | 使用方式 |
| --- | --- |
| 跟隨系統（預設） | 使用系統的 HTTPS 代理設定和可用的代理環境變數。使用 PAC 指令碼或僅設定系統 SOCKS 時，建議改用手動代理。 |
| 手動代理 | 填寫 `127.0.0.1:7897`、`http://127.0.0.1:7897` 或 `socks5h://127.0.0.1:7897` 等位址，埠以本機設定為準。支援 HTTP、HTTPS、SOCKS5 和 SOCKS5H，不接受帳號密碼。點「儲存」或「儲存並檢查更新」。 |
| 關閉代理（直接連線） | 版本查詢和應用程式內下載繞過應用程式層代理，直到切換連線方式。 |

代理設定適用於版本查詢、清單和應用程式內更新套件下載。「下載 PKG」和「版本發行記錄」使用預設瀏覽器，遵循瀏覽器的網路設定。AI 宿主、本機介面和藍牙連線各自沿用原有設定。

![關於頁中的手動代理和版本查詢結果](docs/assets/zh-TW/settings-updates.png)

## 整合 AI 宿主（可選）

在「設定 → 整合」點「重新偵測」，檢視本機驗證身分和事前檢查詳情。勾選宿主後，在宿主內稽核、信任並重新載入 Hook。想把回答送回宿主時，再選擇該來源支援的互動模式。首次使用可發起一次工作階段，確認頁面顯示「已收到事件」。無需宿主的指令碼可在同一頁「通用 HTTP / CLI」複製本機入口、事件位址、權杖、curl 範例或 hook 指令。

![深色外觀下的整合檢測、逐次互動和 Codex 載入測試](docs/assets/zh-TW/settings-integrations.png)

| 來源 | 可以處理的請求 |
| --- | --- |
| Claude Code | 本機逐次核准、結構化提問 |
| Codex | 原生 Hook 支援逐次核准。由 app-server 代理啟動的工作階段還支援指令核准、檔案核准和結構化提問，無法接管已在執行的桌面工作階段。 |
| WorkBuddy 桌面、WorkBuddy Code CLI / CodeBuddy | 宿主支援對應欄位時可核准和作答 |
| Gemini CLI、Antigravity | 工具呼叫前確認，最終權限仍由宿主判斷 |
| DeepSeek Harness | 另行啟用 [Host-only 外掛程式](integrations/deepseek-harness/README.zh-TW.md)後可提問和核准 |
| 通用 HTTP / CLI | 透過[本機介面](docs/architecture.zh-TW.md)傳送狀態、提問或請求權限 |

權限卡只展示工具名和有限說明，請在宿主核對操作後選擇「允許一次」或「拒絕」。已接收的請求遇到超時、取消或無效答覆時不會自動放行。不同宿主版本的支援範圍、設定路徑和撤銷步驟見[整合指南](docs/desktop-guide.zh-TW.md)。

## ESP32-P4 伴侶

在 Waveshare ESP32-P4-WIFI6-Touch-LCD-4.3 上進入配對，從「設定 → 裝置」掃描並連線。按系統提示輸入配對碼，再核對兩端的裝置確認碼並分別確認。桌面安裝套件不會燒錄板子。

伴侶協定 v3/v4 分開展示八個來源，可按來源篩選待辦、檢查回傳能力、檢視異常原因和倒計時。可在板上逐次核准、選擇答案，也可帶著已有選擇轉到電腦輸入文字。電腦鎖定時隱藏工作內容。舊版 v2 連線保留七來源統計。新版板端韌體的主頁和藍牙連線頁採用深色湖面佈局。

「設定 → 裝置連線」提供離線韌體更新模擬，包括傳輸、暫停、續傳、驗證和確認啟用。真實藍牙燒錄尚未開放，板端韌體仍需單獨建置與燒錄。

[韌體與配對說明](firmware/esp32-p4-companion/README.zh-TW.md) · [裝置協定](docs/device-protocol.zh-TW.md)

## 本機資料與開發

無需帳號，無遙測。設定和寵物套件儲存在 `~/.islet-pet/`。安裝或移除 Hook 前會備份已有設定，只修改本應用程式的標記項目。本機 HTTP 入口僅監聽 `127.0.0.1`，寫操作需要執行時權杖。自動和手動檢查版本時僅讀取公開發行資訊，不提交工作階段、回答或權杖。

原始碼使用 Tauri 2、Rust stable、React、Node.js 22 和 pnpm 10。在 macOS 上安裝 Xcode Command Line Tools 後，可在倉庫根目錄執行以下指令。

```bash
pnpm install --frozen-lockfile
pnpm --filter @islet-pet/desktop build
pnpm --filter @islet-pet/desktop test
cargo test --workspace --locked
node --test integrations/deepseek-harness/tests/*.test.mjs
pnpm package:macos
```

[從原始碼執行與隔離驗證](docs/desktop-guide.zh-TW.md#從原始碼執行) · [架構與事件協定](docs/architecture.zh-TW.md) · [發行說明](docs/releases/v0.2.3.zh-TW.md) · [MIT 許可證](LICENSE)
