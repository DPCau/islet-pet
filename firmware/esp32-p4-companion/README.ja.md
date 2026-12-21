# Islet Pet ESP32-P4 コンパニオン

[简体中文](README.md) · [English](README.en.md) · [繁體中文](README.zh-TW.md) · **日本語**

[ホーム](../../README.ja.md)

Waveshare ESP32-P4-WIFI6-Touch-LCD-4.3 用 ESP-IDF / LVGL ファームウェアです。起動時は Bluetooth 画面、接続・身元確認後にペットとタスク状態を表示します。設定には画面方向、ビルド時に有効化する状態プレビュー、タッチテストがあります。ボードコードは [board_waveshare_p4_43.c](main/board_waveshare_p4_43.c)。

P4 Bluedroid GATT と ESP32-C6 ESP-Hosted 1.4.7 slave で無線を実装します。初期化失敗時も Bluetooth 利用不可の画面、設定、タッチテストが利用できます。板の UI はデスクトップ言語とは独立した簡体字中国語です。

## 画面方向と保留項目

板の「设置 → 屏幕方向」で横屏 800×480 または竖屏 480×800 を選び「保存并重启」で再起動します。表示とタッチ座標が適用・保存されます。「返回」は保存せず、読み取れる設定がなければ縦画面です。

v3 対応 macOS アプリとの信頼確立後は「设置 → 宿主接入」で 8 連携元（1 ページ 4 項目）を確認し更新できます。ホスト側の信頼と再読み込みは必要です。切断・ロック・旧版接続中は利用不可。ホームと Bluetooth 待受は暗い湖畔のデザイン。信頼済み状態受信後はペットを表示、保留がある場合だけボタンを表示し、ロック・切断で消去、完了時は短い祝福状態になります。

連携元をタップして絞り込み、「查看待办」で全項目を表示します。権限は「允许一次」または「拒绝」を選び「检查选择 → 确认提交」。複数問は移動・修正可能、未回答があれば該当問へ戻ります。「在电脑填写」は現在の選択を PC に引き継ぎます。カウントダウンは目安で、PC が期限と状態を再検証します。

## ボード構成

| 部品 | 構成 |
| --- | --- |
| MCU | ESP32-P4 rev3.x、識別済み rev3.2 ECO7、Flash 32 MB |
| 表示 | ST7701、480×800、MIPI-DSI 2 lane 各 500 Mbps、30 MHz、リセット GPIO27、バックライト GPIO26 |
| タッチ | GT911、SDA GPIO7、SCL GPIO8、400 kHz、0x5D→0x14、ポーリング、RST/INT NC、480×800、交換・反転なし |
| 無線 | ESP32-C6-MINI-1、SDIO (CLK18 CMD19 D0–D3 14–17 EN54、4-bit 20 MHz)。ESP-Hosted 1.4.7 slave が必要。工場出荷版の互換性は未検証 |

[製品概要](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/) · [書き込み](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/Firmware-Flashing/) · [ESP-IDF](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/ESP-IDF/) · [資料](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/Resources-And-Documents/) · [BSP 1.0.1](https://components.espressif.com/components/waveshare/esp32_p4_wifi6_touch_lcd_4_3/versions/1.0.1)

## ローカルビルド

ESP-IDF 5.5.5 を有効にしリポジトリルートで実行します。板の接続は不要です。

```bash
idf.py -C firmware/esp32-p4-companion build
```

[sdkconfig.defaults](sdkconfig.defaults) で Hosted、BLE、BLE 4.2 GAP、カスタムパーティションを有効化し espressif/esp_hosted 1.4.7 に固定します。既存の無視対象 sdkconfig は新しい既定値を継承しないため、バックアップして移動後に再ビルドします。

現行約 1.76 MB は旧 1 MB アプリ領域を超えます。[partitions.csv](partitions.csv) は 3 MB に拡張し NVS（0x9000、24 KB）、PHY（0xf000、4 KB）、アプリ開始 0x10000 を維持します。**旧 1 MB 領域へ新アプリだけを書き込んではいけません。** 完全レイアウトは bootloader 0x2000、パーティション表 0x8000、アプリ 0x10000。0x8000 の書き込みは起動メタデータを変えるので事前にバックアップし別途確認してください。

[hosted_guard.cmake](hosted_guard.cmake) は Hosted のコピーを作り BLE タスクへ初期化を移し GPIO54 で C6 EN を 50 ms Low→High にします。SDIO/接続タイムアウトでもオフライン画面は利用できます。rev3.2 実機では既存 C6 を再利用し SDIO、Hosted、HCI、GATT 登録を検証済み。IDF 5.5.5/TinyCrypt は P4 LE Secure Connections の 0x58 エラーに対する ECC 修正をビルドコピーに適用します：[問題 #19002](https://github.com/espressif/esp-idf/issues/19002)、[修正](https://github.com/espressif/esp-idf/commit/9fd7cb7e606)。

idf.py -C firmware/esp32-p4-companion menuconfig の Islet Pet → Enable offline snapshot preview を有効にして再ビルド後、「设置 → 状态预览」、「下一项」、「返回」を利用できます。既定オフ、内蔵データで無線も画面設定の書き込みもありません。[Source Han Sans サブセット](main/SourceHanSansSC-OFL.txt) を使用し、LVGL 取得後 python3 firmware/esp32-p4-companion/generate_fonts.py で 20/28 px 字形を生成、--check で確認します。

[デバイスプロトコル](../../docs/device-protocol.ja.md)を参照。v3/v4 は Mbed TLS TLS 1.3、鍵エクスポート、ALPN（CONFIG_MBEDTLS_SSL_ALPN=y）が必要。更新はデスクトップで模擬でき、実機は v4 query のみ対応します。

LVGL 取得後 C/C++ コンパイラ、CMake、zlib 開発ファイルを用意します。以下はメモリフレームバッファ・模擬タッチだけを使い、シリアル・BLE は使いません。

```bash
ISLET_TEST_UBSAN=1 bash scripts/test-firmware-host.sh
ISLET_TEST_UBSAN=1 bash scripts/test-companion-ui.sh
```

## P4 アプリのみ更新

本プロジェクトと同じ 3 MiB factory パーティション表を確認できる板だけが対象です。不明ならバックアップして実表を確認。サイズ・アドレスから推測せず同じレイアウトの正常イメージを保存します。app-flash_args が 0x10000 islet_p4_companion.bin の一行だけであることを確認し PORT を P4 の実 USB ダウンロードポートに設定します。

```bash
idf.py -C firmware/esp32-p4-companion -p "$PORT" app-flash
```

ビルドの -B / -D SDKCONFIG 引数があれば同じものを使います。app-flash は bootloader、パーティション、NVS、PHY、C6 を変更しません。flash、erase-flash、ベンダー復元で代替しないでください。

### 独立読み戻し

モニター開始前、ESP-IDF 5.5.5 の esptool 4.x で 0x10000 のアプリ相当バイト数だけ読み戻します（NVS 等は対象外）。BUILD_DIR と PORT を今回の値に設定します。

```bash
(
  set -e
  APP_BIN="${BUILD_DIR:?ビルドディレクトリを指定}/islet_p4_companion.bin"
  test -s "$APP_BIN"
  APP_BYTES=$(wc -c < "$APP_BIN" | tr -d '[:space:]')
  test "$APP_BYTES" -le 3145728
  READBACK_DIR=$(mktemp -d "${TMPDIR:-/tmp}/islet-p4-readback.XXXXXXXX")
  READBACK="$READBACK_DIR/app.bin"
  python -m esptool --chip esp32p4 --port "${PORT:?P4 ポートを指定}" \
    read_flash 0x10000 "$APP_BYTES" "$READBACK"
  cmp "$APP_BIN" "$READBACK"
  shasum -a 256 "$APP_BIN" "$READBACK"
)
```

cmp が無出力で終了 0、SHA-256 が一致すればバイトは同一です。read_flash はダウンロードモードへ入り再起動することがありますが書き込みません。失敗時はポート、ビルド、平文読み出し許可を確認し、消去や安全設定変更で回避しないでください。一致しても起動成功とは限りません。idf.py -C firmware/esp32-p4-companion -p "$PORT" monitor（同じカスタム引数）でコールドブートの ELF file SHA256 を照合します。

### 無線の起動診断

| ログ・現象 | 判断 |
| --- | --- |
| Reset slave using GPIO[54] 後 sdmmc_init_ocr … 0x107 / sdio card init failed | SDIO 初期化未完了。Hosted 前であり C6 版や破損の証拠ではない |
| SDIO Host operating in STREAMING MODE、Base transport is set-up なし、Failed to get ESP_Hosted slave transport up | SDIO 成功、Hosted 握手未完了。互換 slave と双方設定を確認 |
| Base transport is set-up、GATT service ready または待受画面なし | P4 BLE 初期化と広告を確認。GATT 登録だけでは広告成功を示さない |
| 待受画面と PC の検出 | 明示接続・ペアリング・同期を検証。名前は信頼の根拠ではない |

[Waveshare 04_wifistation](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/ESP-IDF/#04_wifistation) は SDIO 比較用で BLE 検証ではありません。IDF 5.5.5、Hosted 1.4.7、Wi-Fi Remote 0.14.5 ではピン、4-bit、ストリーム設定が同じです。例の上限 40 MHz と本アプリ 20 MHz の差だけで認識段階の 0x107 を説明できません。例の High→Low→High は修正前の本アプリの挙動を証明しません。例はオフラインビルドのみ、異なるパーティションで、アプリ更新や C6 復旧に使わないでください。

## 実機検証：検出、ペアリング、同期

v1 のスキャン、初回ペアリング、保護購読、状態適用、明示再接続、v2 の保護購読と TLS 握手は実機で確認済みです。以下は双方向確認とその後の動作の検証手順です。初回は未ペアの組み合わせを使用し、既存ボンディングではコードが出ないことがあります。板は製品 UI のままにします。

### macOS パッケージ準備

```bash
node scripts/bundle.mjs --debug --bundles app --ci --no-sign
APP="target/$(rustc --print host-tuple)/debug/bundle/macos/Islet Pet.app"
plutil -extract NSBluetoothAlwaysUsageDescription raw -o - "$APP/Contents/Info.plist"
TEST_HOME="$(mktemp -d "${TMPDIR:-/tmp}/islet-pet-ble.XXXXXXXX")"
mkdir "$TEST_HOME/data" "$TEST_HOME/hosts"
ISLET_PET_HOME="$TEST_HOME/data" ISLET_PET_HOSTS_HOME="$TEST_HOME/hosts"   "$APP/Contents/MacOS/islet-pet-desktop"
```

plist は Bluetooth 用途を出力します。一時データで起動し終了後はアプリを閉じます。OS の Bluetooth 権限は操作者が判断。エラー時は PC の無線と権限を先に確認し、一時領域では OS の保存済みボンディングは分離されません。

1. 板で「进入配对」、PC の「設定 → デバイス」でスキャン・接続、OS に板コードを入力します。
2. 両端のコード一致を確認し板「确认设备」、PC 側も確認します。信頼後にホーム表示・ペット同期。
3. iPets-default / iPets-round を切り替えて転送と素材置換を確認。デスクトッププレビューで作業、保留、回答、引き継ぎを試します。
4. 双方 v3 なら板の「设置 → 宿主接入」で 8 連携元と更新を確認。空ホストディレクトリなら汎用はリクエスト単位。保留の絞り込み、期限、取消、PC 引き継ぎをテストします。
5. PC をロックし待機ペットとロック表示、保留・連携ページが利用できないことを確認。明示切断で Bluetooth ページに戻り、手動接続で自動再接続が再開します。
6. 横・縦画面でホーム、保留、設定、タッチテストを確認します。

## C6 コプロセッサファームウェア

P4 設定で espressif__esp_hosted の slave を展開し、IDF 5.5.5 環境で実行します。

```bash
bash scripts/build-c6-hosted-slave.sh
```

.tmp/p4-radio/ にコピーしてビルドするだけでシリアル・書き込みは使いません。未提供 Wi-Fi VHT マクロの無効化と STA フィールド reserved1 の修正を適用します。ESP32-C6、4 MB Flash、network_adapter.bin 約 1.15 MB。bootloader 0x0、表 0x8000、ota_data_initial 0xd000、アプリ 0x10000。パスと SHA-256 を出力します。C6 のダウンロード配線と実機書き込みは未検証です。

[Waveshare 回路図](https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-4.3/blob/main/schematic/ESP32-P4-WIFI6-Touch-LCD-4.3-schematic.pdf)：USB ダウンロードは P4、C6 の UART、IO9、GND は P1。0x107 は SDIO タイムアウトで C6 の版の証拠ではありません。[Hosted SDIO OTA](https://github.com/espressif/esp-hosted-mcu/blob/3654005fa4b0306a1d85e15b3157b0e76da5ca06/docs/sdio.md) には確立済みリンクが必要です。

## オフラインテスト

Bash、GCC/Clang 互換コンパイラ cc（CC 指定可能）が必要です。実機、無線、IDF 不要。状態適用と ACK を模擬し、GATT 検証とは別です。Rust/C 相互運用も実機不要です。

```bash
bash scripts/test-firmware-host.sh
ISLET_TEST_UBSAN=1 bash scripts/test-firmware-host.sh
cargo test --locked -p islet-pet-desktop --lib devices::tests::cross_language::c_receiver_interop -- --ignored --exact
```
