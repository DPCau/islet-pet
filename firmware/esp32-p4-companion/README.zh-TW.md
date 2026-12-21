# Islet Pet ESP32-P4 伴侶裝置

[简体中文](README.md) · [English](README.en.md) · **繁體中文** · [日本語](README.ja.md)

[返回首頁](../../README.zh-TW.md)

此工程是 Waveshare ESP32-P4-WIFI6-Touch-LCD-4.3 的 ESP-IDF / LVGL 韌體。啟動後進入藍牙介面，連線並確認裝置身分後才顯示桌面寵物和工作狀態；設定中包含螢幕方向、狀態預覽（啟用建置選項時）和觸控自檢。板級程式碼集中在 [board_waveshare_p4_43.c](main/board_waveshare_p4_43.c)。

無線實現由 P4 上的 Bluedroid GATT 服務和板載 ESP32-C6 的 ESP-Hosted 1.4.7 slave 組成。P4 韌體在設定中顯示無線狀態。無線初始化失敗時，藍牙頁顯示「藍牙不可用」，並可進入設定與觸控自檢。

板端目前仍顯示簡體中文；以下繁體標示是操作說明，實際按鈕文字以板端為準。

## 螢幕方向

在板子上點 **設定 → 螢幕方向**，選擇 **橫屏（800×480）** 或 **豎屏（480×800）**，再點 **儲存並重新啟動**。重新啟動時同時應用程式顯示佈局和觸控座標，之後會記住所選方向。「返回」不儲存；沒有可讀取的設定時預設豎屏。此設定不需要桌面應用程式或藍牙。

## 八來源與宿主整合

與支援伴侶協定 v3 的 macOS 應用程式建立信任後，可在「設定 → 宿主整合」檢視八個來源。每頁顯示四項，點「重新整理」重新檢查。顯示的能力來自電腦設定，首次使用仍須按宿主要求確認並重新載入。藍牙離線、電腦鎖定或連線舊版桌面時此入口不可用。

橫豎屏的藍牙連線頁和主頁採用深色湖面佈局。等待連線時顯示月亮和連線操作，收到已信任電腦的狀態後進入桌面寵物主頁。待辦按鈕僅在有待辦時顯示，鎖屏或中斷連線時清空來源和待辦，完成後短暫顯示慶祝狀態。

點主頁來源圖示篩選待辦，點「檢視待辦」檢視全部。授權須選擇「允許一次」或「拒絕」，再點「檢查選擇 → 確認提交」。多題可往返修改，缺答時返回缺答題。選「在電腦填寫」可帶著目前選擇轉到動態島。倒計時僅供參考，網路傳輸會產生偏差，電腦在處理提交時再次核對截止時間和請求狀態。

## 板級設定

| 部件 | 設定 |
| --- | --- |
| 主控 | ESP32-P4 rev3.x，已識別的主控為 rev3.2（ECO7），Flash 32 MB |
| 螢幕 | ST7701，480×800 豎屏，雙 lane MIPI-DSI（每 lane 500 Mbps），30 MHz 畫素時鐘，重設 GPIO27，背光 GPIO26 |
| 觸控 | GT911 電容觸控，SDA GPIO7、SCL GPIO8，預設 400 kHz。BSP 依次探測 7 位位址 0x5D、0x14，以輪詢讀取，RST 和 INT 均設定為 NC。豎屏座標範圍 480×800，交換和映象均關閉 |
| 無線 | 板載 ESP32-C6-MINI-1，P4 經 SDIO 連線（CLK 18、CMD 19、D0–D3 14–17、EN 54，4-bit、20 MHz）。需要 ESP-Hosted 1.4.7 slave；未驗證板載出廠韌體的相容性 |

[產品總覽](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/) · [韌體燒錄](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/Firmware-Flashing/) · [ESP-IDF](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/ESP-IDF/) · [相關資料](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/Resources-And-Documents/) · [Waveshare BSP 1.0.1](https://components.espressif.com/components/waveshare/esp32_p4_wifi6_touch_lcd_4_3/versions/1.0.1)

## 本機建置

啟用 ESP-IDF 5.5.5 環境後，從倉庫根目錄執行以下指令。該指令生成 P4 韌體產物，無需連線開發板。

```bash
idf.py -C firmware/esp32-p4-companion build
```

新建設定會從 [sdkconfig.defaults](sdkconfig.defaults) 啟用 Hosted、BLE、BLE 4.2 GAP API 和自定義分割區表；依賴鎖定在 `espressif/esp_hosted` 1.4.7。`sdkconfig` 是本機的被忽略檔案：如果工程裡已有舊預覽建置留下的 `sdkconfig`，它不會自動繼承新增的預設值，請先備份並移走後重新建置。

目前韌體約 1.76 MB，超過舊單應用程式分割區的 1 MB；[partitions.csv](partitions.csv) 將應用程式分割區擴大為 3 MB，同時保留 NVS（`0x9000`，24 KB）、PHY（`0xf000`，4 KB）和 `0x10000` 的應用程式起始位址。**不能只把新應用程式寫到舊 1 MB 分割區**；完整建置的佈局是 bootloader `0x2000`、新分割區表 `0x8000`、應用程式 `0x10000`。寫入 `0x8000` 會改變載入程式讀取的分割區元資料，燒錄前必須備份並單獨確認，不能把它當作普通的僅應用程式更新。

[hosted_guard.cmake](hosted_guard.cmake) 在建置時為 Hosted 1.4.7 生成原始碼副本，將初始化放到 BLE 工作中，並讓 GPIO54 將 C6 EN 拉低 50 ms 後拉高。SDIO 初始化失敗或連線等待超時時，板端仍可顯示離線介面。已在 ESP32-P4 rev3.2 實板上覆用板載 C6 韌體，驗證了 SDIO 初始化、Hosted 握手、HCI over SDIO 和 GATT 服務註冊。

使用 ESP-IDF 5.5.5 和預設的 TinyCrypt 時，建置會自動應用程式 Espressif 的 ECC 修復到建置目錄中的原始碼副本。該修復處理 P4 在 LE Secure Connections 金鑰驗證階段出現的 `0x58` 錯誤。詳見 [Espressif 問題 #19002](https://github.com/espressif/esp-idf/issues/19002) 和[上游修復](https://github.com/espressif/esp-idf/commit/9fd7cb7e606)。

在 `idf.py -C firmware/esp32-p4-companion menuconfig` 的 **Islet Pet** 選單啟用 **Enable offline snapshot preview** 後重建，可從 **設定 → 狀態預覽** 開啟預覽，用 **下一項** 瀏覽內建狀態，點 **返回** 回到設定。該選項預設關閉；樣例不來自桌面，不使用無線，也不寫螢幕方向設定。介面統一使用 [思源黑體子集](main/SourceHanSansSC-OFL.txt)。建置下載鎖定的 LVGL 元件後，從倉庫根目錄執行 `python3 firmware/esp32-p4-companion/generate_fonts.py` 可按介面文字生成 20 和 28 畫素字型檔。加 `--check` 可檢查字型檔是否覆蓋目前文案並與生成結果一致。

裝置資料格式見 [伴侶裝置協定](../../docs/device-protocol.zh-TW.md)。v3 和 v4 需要啟用 Mbed TLS 的 TLS 1.3、金鑰匯出及 ALPN。使用已有本機設定時請確認 `CONFIG_MBEDTLS_SSL_ALPN=y`。桌面裝置設定頁可演示韌體更新流程，目前板端僅提供 v4 查詢並拒絕實際韌體傳輸。

建置韌體獲取 LVGL 後，安裝本機 C/C++ 編譯器、CMake 和 zlib 開發檔案，在倉庫根目錄執行以下無頭測試。測試透過記憶體幀緩衝模擬橫豎屏與觸控，不開啟序列埠或藍牙。

~~~bash
ISLET_TEST_UBSAN=1 bash scripts/test-firmware-host.sh
ISLET_TEST_UBSAN=1 bash scripts/test-companion-ui.sh
~~~

## 僅更新 P4 應用程式

這一步只適用於**已確認安裝了與本工程相同的 3 MiB `factory` 分割區表**的板。如果現有分割區佈局未知，先備份並核對板上的分割區表，不要用映象大小或預設的 `0x10000` 起始位址推斷分割區容量。先保留一個可用的 P4 映象，便於在同一分割區佈局下回退。

建置完成後，檢查建置目錄內 `app-flash_args` 僅列出 `0x10000 islet_p4_companion.bin` 一條映象記錄。將 `PORT` 設為實際的 P4 USB 下載序列埠，確認後執行下列指令（若建置時指定了 `-B` 或 `-D SDKCONFIG=…`，這裡用相同引數）：

```bash
idf.py -C firmware/esp32-p4-companion -p "$PORT" app-flash
```

`app-flash` 不更新引導、分割區表、NVS、PHY 或 C6。不要用 `flash`、`erase-flash` 或微雪的一鍵還原替代此操作。

### 獨立讀回應用程式分割區

燒錄成功後、啟動序列埠監控程式前，可用 ESP-IDF 5.5.5 環境中的 esptool 4.x 做一次獨立讀回。先把 `BUILD_DIR` 設為本次燒錄使用的建置目錄。只從 `0x10000` 讀取與原映象相同的位元組數，不讀回 NVS 或其他分割區：

```bash
(
  set -e
  APP_BIN="${BUILD_DIR:?請指定本次燒錄的建置目錄}/islet_p4_companion.bin"
  test -s "$APP_BIN"
  APP_BYTES=$(wc -c < "$APP_BIN" | tr -d '[:space:]')
  test "$APP_BYTES" -le 3145728
  READBACK_DIR=$(mktemp -d "${TMPDIR:-/tmp}/islet-p4-readback.XXXXXXXX")
  READBACK="$READBACK_DIR/app.bin"
  python -m esptool --chip esp32p4 --port "${PORT:?請指定 P4 下載序列埠}" \
    read_flash 0x10000 "$APP_BYTES" "$READBACK"
  cmp "$APP_BIN" "$READBACK"
  shasum -a 256 "$APP_BIN" "$READBACK"
)
```

`cmp` 無輸出、退出碼為 0，且兩份 SHA‑256 一致，表示應用程式分割區位元組與本次映象相同。`read_flash` 會讓 P4 進入下載模式並可能重新啟動，但不燒錄；若讀回失敗或位元組不一致，先核對序列埠、建置目錄和裝置是否允許明文讀回，不要用擦除或改變安全設定來繞過。讀回一致仍不證明應用程式正常啟動：再用 `idf.py -C firmware/esp32-p4-companion -p "$PORT" monitor`（如有自定義建置引數則沿用）檢視冷啟動記錄檔。

### 從啟動記錄檔定位無線故障

先核對冷啟動記錄檔中的 `ELF file SHA256` 是否對應剛寫入的應用程式，再按順序看以下標誌：

| 記錄檔或實板現象 | 如何判斷 |
| --- | --- |
| `Reset slave using GPIO[54]`，隨後 `sdmmc_init_ocr … 0x107` / `sdio card init failed` | P4 發出了重設，但 SDIO 初始化未完成；還沒到 Hosted 握手。不能僅憑超時判斷 C6 韌體版本、損壞或未燒錄。 |
| `SDIO Host operating in STREAMING MODE`，但沒有 `Base transport is set-up`，隨後 `Failed to get ESP_Hosted slave transport up` | SDIO 初始化已完成，Hosted 握手未完成。優先核對從端是否執行與主機相容的 Hosted 傳輸，以及雙方設定，而不是排查桌面藍牙。 |
| `Base transport is set-up`，但沒有 `GATT service ready`，或實屏未顯示「等待電腦連線」 | 先查 P4 的藍牙初始化和廣播錯誤。單獨出現 `GATT service ready` 不等於已成功廣播。 |
| 實屏顯示「等待電腦連線」，電腦掃描到裝置 | 可以繼續做明確連線、配對和狀態同步驗收，不以廣播名稱作為可信依據。 |

[微雪 `04_wifistation` 例程](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/ESP-IDF/#04_wifistation)可作為 SDIO 對照，但不驗收 BLE。在 ESP-IDF 5.5.5 下將其依賴固定為 Hosted 1.4.7 和 Wi-Fi Remote 0.14.5，生成的 SDIO 設定使用與本工程相同的引腳、4 位匯流排和流模式。例程預設上限 40 MHz，本工程設定 20 MHz；IDF 在切換至執行頻率之前就進行裝置識別，因此這個差異本身不能解釋 `sdmmc_init_ocr` 超時。未修改的例程依賴仍會執行高→低→高，最後釋放 C6，不能用它的重設行為推斷修改前的本工程行為。例程只做了離線建置，且有自己的分割區佈局；不要把它當成本工程應用程式分割區更新映象或 C6 還原映象。

## 實板驗收：發現、配對與狀態同步

v1 已用 macOS 和 ESP32-P4 rev3.2 驗證掃描、首次配對、受保護的訂閱、狀態同步和明確重新連線。v2 已在同型實板驗證受保護的訂閱與 TLS 握手，雙端人工確認及其後的寵物、待辦和重新連線按下列步驟驗收。

使用一個未配對過的電腦與裝置組合驗證首次配對；已繫結的裝置重新連線不一定再次顯示配對碼。板端留在產品主介面，不開啟內建狀態預覽。

### 準備 macOS 桌面應用程式

安裝倉庫鎖定的前端依賴後，從倉庫根目錄建置測試用應用程式包。使用新包，避免拿不含藍牙功能的舊包驗收：

```bash
node scripts/bundle.mjs --debug --bundles app --ci --no-sign
APP="target/$(rustc --print host-tuple)/debug/bundle/macos/Islet Pet.app"
plutil -extract NSBluetoothAlwaysUsageDescription raw -o - "$APP/Contents/Info.plist"
```

最後一行應列印藍牙用途宣告。用空目錄隔離桌面資料與宿主檢測，不需要真實宿主。以下指令從同一終端啟動這個包；驗收結束後退出應用程式：

```bash
TEST_HOME="$(mktemp -d "${TMPDIR:-/tmp}/islet-pet-ble.XXXXXXXX")"
mkdir "$TEST_HOME/data" "$TEST_HOME/hosts"
ISLET_PET_HOME="$TEST_HOME/data" ISLET_PET_HOSTS_HOME="$TEST_HOME/hosts" \
  "$APP/Contents/MacOS/islet-pet-desktop"
```

如果 macOS 在首次掃描時提示藍牙權限，由操作者決定是否允許。若掃描報藍牙不可用，先確認系統藍牙開啟、目前應用程式有藍牙權限，再判斷是否是板端問題。臨時目錄不會隔離 macOS 系統儲存的藍牙繫結，不能用它模擬首次配對。

### 驗收步驟

1. 板端點 **進入配對**。桌面在 **設定 → 裝置** 掃描並連線這塊板，按 macOS 系統提示輸入板端的藍牙配對碼。
2. 分別核對兩端顯示的裝置確認碼，在板上點 **確認裝置**，電腦上點 **號碼一致**。裝置確認成功後顯示主介面並開始同步目前寵物。
3. 在桌面切換 iPets-default 和 iPets-round，檢視板端進度和資源替換。桌面演示可用於測試工作中、待處理、待辦內容和轉到電腦輸入。
4. 兩端均支援 v3 時，開啟 **設定 → 宿主整合**，逐頁核對八個來源和重新整理結果。使用空的宿主目錄時，通用應顯示「按請求」。回到主頁，點有待辦的來源，核對篩選和倒計時。使用測試請求檢查取消、過期及電腦接續。
5. 鎖定電腦，觀察板端保留待機寵物並顯示「電腦已鎖定」，確認待辦和宿主整合頁均不可用。主動中斷連線時應返回藍牙頁，電腦再次手動連線後還原自動重新連線。
6. 分別切換橫屏和豎屏，確認主介面、待辦、設定和觸控自檢均可操作。

## C6 協處理器韌體

需要先完成上面的 P4 設定，使元件管理器展開 `espressif__esp_hosted` 的 `slave` 原始碼；然後在已啟用的 ESP-IDF 5.5.5 環境中執行：

```bash
bash scripts/build-c6-hosted-slave.sh
```

指令碼只在 `.tmp/p4-radio/` 下複製原始碼並建置，不開啟序列埠也不燒錄。它應用程式兩處 IDF 5.5.5 相容改動：關閉 Hosted 1.4.7 引用但目前 IDF 未提供的 Wi-Fi VHT 位宏，以及把 STA 保留欄位名改為 `reserved1`。成功產物是 ESP32-C6、4 MB Flash 的 `network_adapter.bin`（目前約 1.15 MB），佈局為 bootloader `0x0`、分割區表 `0x8000`、`ota_data_initial` `0xd000`、應用程式 `0x10000`；完整路徑和 SHA-256 由指令碼末尾列印。此指令碼不負責燒錄，C6 的下載模式接線與實板燒錄尚未驗證。

按[微雪原理圖](https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-4.3/blob/main/schematic/ESP32-P4-WIFI6-Touch-LCD-4.3-schematic.pdf)，板載 USB 下載序列埠接 P4；C6 的 UART、IO9 和 GND 單獨引出到 P1。若 P4 記錄檔在 `sdmmc_init_ocr` 報 `0x107`，表示 SDIO 初始化超時，不能僅憑此判斷 C6 韌體版本。此時也不能使用 [Hosted SDIO OTA](https://github.com/espressif/esp-hosted-mcu/blob/3654005fa4b0306a1d85e15b3157b0e76da5ca06/docs/sdio.md)，該方式需要已建立的 Hosted 鏈路。

分片、狀態快照、接收器和預覽資料源可以在宿主機測試，無需 ESP-IDF、藍牙或開發板。測試以模擬介面回呼驗證快照應用程式順序和 `state.ack`；這些測試不開啟無線，也不代替實板 GATT 驗收。需要 Bash 和 GCC/Clang 相容的 C 編譯器（預設 `cc`，可用 `CC` 指定可執行檔案）。從倉庫根目錄執行：

```bash
bash scripts/test-firmware-host.sh
# 若編譯器支援 UBSan，可按 macOS CI 的設定執行：
ISLET_TEST_UBSAN=1 bash scripts/test-firmware-host.sh
```

也可從倉庫根目錄執行桌面 Rust 與板端 C 的雙向互操作測試。它需要桌面 Rust 測試環境和 GCC/Clang 相容的 C 編譯器（預設 `cc`，可用 `CC` 指定可執行檔案），無需連線裝置：

```bash
cargo test --locked -p islet-pet-desktop --lib devices::tests::cross_language::c_receiver_interop -- --ignored --exact
```
