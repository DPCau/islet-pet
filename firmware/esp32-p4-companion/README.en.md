# Islet Pet ESP32-P4 companion

[简体中文](README.md) · **English** · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md)

[Home](../../README.en.md)

ESP-IDF / LVGL firmware for Waveshare ESP32-P4-WIFI6-Touch-LCD-4.3. Boots into Bluetooth connection UI; after connection and identity confirmation shows pet and task state. Settings include orientation, offline preview (if enabled) and touch test. Board code: [board_waveshare_p4_43.c](main/board_waveshare_p4_43.c).

Radio uses P4 Bluedroid GATT and onboard ESP32-C6 ESP-Hosted 1.4.7 slave. If radio init fails, the Bluetooth page shows unavailable, while Settings and touch test remain accessible. Board UI remains Simplified Chinese independently of desktop language.

## Orientation and pending items

On the board choose 设置 → 屏幕方向 (Settings → orientation), 横屏 800×480 or 竖屏 480×800, then 保存并重启 (save/restart). Display and touch coordinates apply on reboot and persist. Back does not save; default portrait if no readable preference.

With a trusted v3-capable macOS app, 设置 → 宿主接入 shows eight sources, four per page; refresh rechecks desktop configuration. Host trust/reload is still required. Unavailable offline, locked or with older desktop. The dark lakeside home and Bluetooth page show moon/connection while waiting; after trusted state arrives, home shows the pet. Pending button appears only when needed; lock/disconnect clears pending and sources; completion briefly celebrates.

Tap a source to filter, 查看待办 for all. Permission requires 允许一次 or 拒绝, then 检查选择 → 确认提交. Navigate between questions, missing answers return to unanswered question. 在电脑填写 hands off current selections. Countdown is approximate; desktop revalidates deadlines and request state.

## Board configuration

| Part | Configuration |
| --- | --- |
| MCU | ESP32-P4 rev3.x, detected rev3.2 ECO7, 32 MB Flash |
| Display | ST7701, 480×800, two MIPI-DSI lanes 500 Mbps each, 30 MHz pixel clock, reset GPIO27, backlight GPIO26 |
| Touch | GT911, SDA GPIO7, SCL GPIO8, 400 kHz, probe 0x5D then 0x14, polling, RST/INT NC, portrait 480×800 no swap/mirror |
| Radio | ESP32-C6-MINI-1 over SDIO (CLK18 CMD19 D0–D3 14–17 EN54, 4-bit 20 MHz), ESP-Hosted 1.4.7 slave required; factory firmware compatibility not verified |

[Product overview](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/) · [Flashing](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/Firmware-Flashing/) · [ESP-IDF](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/ESP-IDF/) · [Resources](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/Resources-And-Documents/) · [BSP 1.0.1](https://components.espressif.com/components/waveshare/esp32_p4_wifi6_touch_lcd_4_3/versions/1.0.1)

## Local build

Activate ESP-IDF 5.5.5 and run from repository root; no board needed:

```bash
idf.py -C firmware/esp32-p4-companion build
```

[sdkconfig.defaults](sdkconfig.defaults) enables Hosted, BLE, BLE 4.2 GAP and custom partition table. espressif/esp_hosted pinned 1.4.7. Existing ignored sdkconfig won't inherit new defaults; back it up and move it before rebuilding.

Current binary ~1.76 MB exceeds the old 1 MB app partition. [partitions.csv](partitions.csv) expands to 3 MB retaining NVS (0x9000, 24 KB), PHY (0xf000, 4 KB) and app offset 0x10000. **Do not write the new app into the old 1 MB partition.** Full layout: bootloader 0x2000, partition table 0x8000, app 0x10000. Writing 0x8000 alters boot partition metadata; back up and explicitly confirm separately before doing so.

[hosted_guard.cmake](hosted_guard.cmake) creates a Hosted source copy, moves init into BLE task and pulls C6 EN low via GPIO54 for 50 ms then high. UI remains offline-capable on SDIO/connection timeout. On rev3.2 real hardware, onboard C6 firmware was reused and SDIO init, Hosted handshake, HCI over SDIO and GATT registration verified. IDF 5.5.5 with TinyCrypt applies Espressif's ECC fix to build copy for P4 LE Secure Connections error 0x58: [issue #19002](https://github.com/espressif/esp-idf/issues/19002), [fix](https://github.com/espressif/esp-idf/commit/9fd7cb7e606).

In menuconfig (idf.py -C firmware/esp32-p4-companion menuconfig) enable Islet Pet → Enable offline snapshot preview, rebuild, then 设置 → 状态预览, 下一项 to cycle, 返回 to leave. Default off; data is built-in, no wireless or orientation writes. Uses [Source Han Sans subset](main/SourceHanSansSC-OFL.txt). After fetching locked LVGL component, run python3 firmware/esp32-p4-companion/generate_fonts.py for 20/28 px glyphs; --check verifies coverage/generated output.

See [device protocol](../../docs/device-protocol.en.md). v3/v4 require Mbed TLS TLS 1.3, key export and ALPN (CONFIG_MBEDTLS_SSL_ALPN=y). Device settings simulate updates; board only accepts v4 query, not real firmware transfer.

After building/fetching LVGL, install C/C++ compiler, CMake and zlib development files; headless tests use framebuffer and simulated touch, no serial/BLE:

```bash
ISLET_TEST_UBSAN=1 bash scripts/test-firmware-host.sh
ISLET_TEST_UBSAN=1 bash scripts/test-companion-ui.sh
```

## Update only P4 application

Only for boards confirmed to have this project's 3 MiB factory partition table. If uncertain, back up and inspect actual partition table; image size/offset does not prove capacity. Keep a known-working P4 image for rollback on the same layout. Confirm build app-flash_args lists only 0x10000 islet_p4_companion.bin; set PORT to actual P4 USB download serial port, then:

```bash
idf.py -C firmware/esp32-p4-companion -p "$PORT" app-flash
```

Reuse any -B / -D SDKCONFIG arguments from the build. app-flash does not update bootloader, partitions, NVS, PHY or C6. Do not substitute flash, erase-flash or vendor restore.

### Independent readback

Use ESP-IDF 5.5.5 esptool 4.x before monitor. Read only app bytes at 0x10000 (not NVS/other partitions); set BUILD_DIR and PORT for this flash:

```bash
(
  set -e
  APP_BIN="${BUILD_DIR:?Set build directory}/islet_p4_companion.bin"
  test -s "$APP_BIN"
  APP_BYTES=$(wc -c < "$APP_BIN" | tr -d '[:space:]')
  test "$APP_BYTES" -le 3145728
  READBACK_DIR=$(mktemp -d "${TMPDIR:-/tmp}/islet-p4-readback.XXXXXXXX")
  READBACK="$READBACK_DIR/app.bin"
  python -m esptool --chip esp32p4 --port "${PORT:?Set P4 download port}" \
    read_flash 0x10000 "$APP_BYTES" "$READBACK"
  cmp "$APP_BIN" "$READBACK"
  shasum -a 256 "$APP_BIN" "$READBACK"
)
```

cmp exit 0/no output and equal SHA-256 mean exact app bytes. read_flash enters download mode and may reboot but does not write. On failure check port, build and whether plaintext readback is permitted; do not erase or bypass security. Readback is not boot proof: use idf.py -C firmware/esp32-p4-companion -p "$PORT" monitor with matching arguments and compare cold-boot ELF file SHA256.

### Radio boot diagnostics

| Log or observation | Interpretation |
| --- | --- |
| Reset slave using GPIO[54], then sdmmc_init_ocr … 0x107 / sdio card init failed | SDIO init incomplete, before Hosted handshake; timeout alone cannot determine C6 firmware condition |
| SDIO Host operating in STREAMING MODE, no Base transport is set-up, then Failed to get ESP_Hosted slave transport up | SDIO initialized but handshake incomplete; check compatible Hosted slave and configuration first |
| Base transport is set-up, no GATT service ready / no waiting screen | Check P4 BLE init and advertising; GATT registration alone is not proof of advertising |
| Waiting screen and desktop discovers device | Proceed to explicit pairing/state validation; name alone is not trust |

[Waveshare 04_wifistation](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/ESP-IDF/#04_wifistation) is an SDIO comparison, not BLE validation. With IDF 5.5.5, Hosted 1.4.7 and Wi-Fi Remote 0.14.5 it shares pins, 4-bit stream mode. Example max 40 MHz vs project 20 MHz does not itself explain sdmmc_init_ocr timeout (recognition precedes run frequency). Example reset high→low→high is not evidence of this project's former reset. Offline-built only; different partitions, not an app update or C6 recovery image.

## Hardware validation: discovery, pairing, sync

v1 hardware validated scanning, first pairing, protected subscription, snapshot and explicit reconnect; v2 protected subscription and TLS handshake verified. Validate bilateral confirmation and subsequent behavior below. Use never-paired devices for first pairing; existing bonding may suppress pairing code. Keep board in product UI, not offline preview.

### Prepare macOS package

```bash
node scripts/bundle.mjs --debug --bundles app --ci --no-sign
APP="target/$(rustc --print host-tuple)/debug/bundle/macos/Islet Pet.app"
plutil -extract NSBluetoothAlwaysUsageDescription raw -o - "$APP/Contents/Info.plist"
TEST_HOME="$(mktemp -d "${TMPDIR:-/tmp}/islet-pet-ble.XXXXXXXX")"
mkdir "$TEST_HOME/data" "$TEST_HOME/hosts"
ISLET_PET_HOME="$TEST_HOME/data" ISLET_PET_HOSTS_HOME="$TEST_HOME/hosts"   "$APP/Contents/MacOS/islet-pet-desktop"
```

The plist check must print Bluetooth purpose. Run with isolated app/host directories; quit after testing. OS Bluetooth permissions are operator-controlled; check radio and permission before diagnosing the board. Temporary dirs do not isolate OS bonding.

1. Board 进入配对; desktop Settings → Devices scan/connect, enter board pairing code in OS dialog.
2. Compare device confirmation codes and confirm at both ends (确认设备 / matching number). Home and pet sync after trust.
3. Switch iPets-default / iPets-round and check progress and asset replacement. Use desktop Preview for working/pending, response and computer handoff.
4. If both support v3, board 设置 → 宿主接入; check eight sources and refresh. Empty host directory: generic on request. Tap source with pending; verify filter, countdown, cancellation, expiry and handoff using test requests.
5. Lock computer; idle pet and locked message remain, pending and host pages inaccessible. Explicit disconnect returns to Bluetooth, manual connection restores auto reconnect.
6. Test portrait/landscape, home, pending, settings and touch self-test.

## C6 coprocessor firmware

After P4 config expands espressif__esp_hosted slave source, run from activated IDF 5.5.5:

```bash
bash scripts/build-c6-hosted-slave.sh
```

Builds a copy under .tmp/p4-radio/ only, no serial/flashing. Two patches: disable unavailable Wi-Fi VHT macro and use reserved1 STA field. ESP32-C6 4 MB Flash network_adapter.bin ~1.15 MB; layout bootloader 0x0, partition table 0x8000, ota_data_initial 0xd000, app 0x10000. Script prints path/SHA-256. C6 download wiring and real flash unverified.

[Waveshare schematic](https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-4.3/blob/main/schematic/ESP32-P4-WIFI6-Touch-LCD-4.3-schematic.pdf): USB download serial targets P4; C6 UART, IO9, GND on P1. SDIO 0x107 timeout is not C6 version proof; [Hosted SDIO OTA](https://github.com/espressif/esp-hosted-mcu/blob/3654005fa4b0306a1d85e15b3157b0e76da5ca06/docs/sdio.md) needs established link.

## Offline tests

Host C tests require Bash and GCC/Clang-compatible cc (override CC); no IDF, BLE or real board. Snapshot callbacks verify order and ACK, not GATT. Rust/C interoperability similarly runs without device:

```bash
bash scripts/test-firmware-host.sh
ISLET_TEST_UBSAN=1 bash scripts/test-firmware-host.sh
cargo test --locked -p islet-pet-desktop --lib devices::tests::cross_language::c_receiver_interop -- --ignored --exact
```
