#!/usr/bin/env bash
# Build the ESP-Hosted 1.4.7 coprocessor firmware for the board's ESP32-C6.
# This only writes build outputs under .tmp; it never opens a serial port,
# flashes a device, or changes the managed component source tree.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SOURCE="${ISLET_C6_SLAVE_SOURCE:-$ROOT/firmware/esp32-p4-companion/managed_components/espressif__esp_hosted/slave}"
WORK="${ISLET_C6_SLAVE_WORK:-$ROOT/.tmp/p4-radio/c6-slave-repro}"
BUILD="${ISLET_C6_SLAVE_BUILD:-$ROOT/.tmp/p4-radio/c6-slave-repro-build}"

if [ ! -f "$SOURCE/main/slave_control.c" ]; then
    echo "找不到 Hosted 1.4.7 slave 源码：$SOURCE" >&2
    echo "请先在 P4 工程运行 idf.py reconfigure 展开组件，或用 ISLET_C6_SLAVE_SOURCE 指向 esp_hosted/slave。" >&2
    exit 1
fi
if ! command -v idf.py >/dev/null 2>&1; then
    echo "请先在当前 shell 激活 ESP-IDF 5.5.5 环境（export.sh）。" >&2
    exit 1
fi
case "$WORK" in "$ROOT/.tmp/"*) ;; *) echo "WORK 必须位于项目 .tmp 下" >&2; exit 1 ;; esac
case "$BUILD" in "$ROOT/.tmp/"*) ;; *) echo "BUILD 必须位于项目 .tmp 下" >&2; exit 1 ;; esac

rm -rf "$WORK" "$BUILD"
mkdir -p "$WORK"
cp -R "$SOURCE/." "$WORK/"

PYTHON="${IDF_PYTHON_ENV_PATH:+$IDF_PYTHON_ENV_PATH/bin/python}"
PYTHON="${PYTHON:-python3}"
"$PYTHON" - "$WORK/main/slave_control.c" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
source = path.read_text()
old_guard = (
    "#if ESP_IDF_VERSION >= ESP_IDF_VERSION_VAL(5, 5, 0)\n"
    "#define H_WIFI_NEW_RESERVED_FIELD_NAMES 1\n"
    "#define H_WIFI_VHT_FIELDS_AVAILABLE 1\n"
    "#else\n"
)
new_guard = (
    "#if ESP_IDF_VERSION >= ESP_IDF_VERSION_VAL(5, 5, 0)\n"
    "#define H_WIFI_NEW_RESERVED_FIELD_NAMES 1\n"
    "/* IDF 5.5.5 lacks the VHT bit macros referenced by Hosted 1.4.7. */\n"
    "#define H_WIFI_VHT_FIELDS_AVAILABLE 0\n"
    "#else\n"
)
if source.count(old_guard) != 1:
    raise SystemExit("Hosted slave source changed: expected IDF 5.5 version guard not found exactly once")
source = source.replace(old_guard, new_guard, 1)
old_field = "WIFI_CONFIG_STA_SET_RESERVED_VAL(p_a_sta->reserved, p_c_sta->bitmask);"
new_field = "WIFI_CONFIG_STA_SET_RESERVED_VAL(p_a_sta->reserved1, p_c_sta->bitmask);"
if source.count(old_field) != 1:
    raise SystemExit("Hosted slave source changed: expected WiFi reserved field not found exactly once")
path.write_text(source.replace(old_field, new_field, 1))
PY

echo "Hosted 1.4.7 slave 源码已复制并应用 IDF 5.5.5 兼容补丁：$WORK"
env IDF_TARGET=esp32c6 idf.py -C "$WORK" -B "$BUILD" \
    -D "IDF_TARGET=esp32c6" -D "SDKCONFIG=$WORK/sdkconfig" build

"$PYTHON" - "$BUILD" <<'PY'
from hashlib import sha256
from pathlib import Path
import json
import sys

build = Path(sys.argv[1])
flasher = json.loads((build / "flasher_args.json").read_text())
print("\nC6 ESP-Hosted slave 构建完成（尚未刷写）：")
for address, relative in sorted(flasher.get("flash_files", {}).items(), key=lambda pair: int(pair[0], 16)):
    path = build / relative
    if path.is_file():
        data = path.read_bytes()
        print(f"  {address:>8}  {len(data):>9} B  sha256 {sha256(data).hexdigest()}  {relative}")
PY
