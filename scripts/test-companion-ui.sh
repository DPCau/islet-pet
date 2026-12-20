#!/usr/bin/env bash
# Native LVGL framebuffer tests. No serial device, BLE adapter or window is used.
set -euo pipefail
cd "$(dirname "$0")/.."
firmware="$PWD/firmware/esp32-p4-companion"
ui="$firmware/tests/ui"
lvgl="$firmware/managed_components/lvgl__lvgl"
build="$PWD/.tmp/companion-lvgl"
if [[ ! -f "$lvgl/CMakeLists.txt" ]]; then
  echo '请先构建 P4 固件以获取锁定的 LVGL 组件' >&2
  exit 1
fi
cmake -S "$lvgl" -B "$build" -DLV_BUILD_CONF_PATH="$ui/lv_conf.h" \
  -DCONFIG_LV_BUILD_DEMOS=OFF -DCONFIG_LV_BUILD_EXAMPLES=OFF -DCONFIG_LV_USE_THORVG_INTERNAL=OFF
cmake --build "$build" --target lvgl -j 2
flags=(-std=c11 -O1 -DLV_KCONFIG_IGNORE -DLV_LVGL_H_INCLUDE_SIMPLE -DLV_CONF_PATH="\"$ui/lv_conf.h\"")
if [[ "${ISLET_TEST_UBSAN:-0}" == 1 ]]; then
  flags+=(-fsanitize=undefined -fno-sanitize-recover=all)
fi
"${CC:-cc}" "${flags[@]}" -I"$ui" -I"$lvgl" -I"$lvgl/src" -I"$build" -I"$firmware/main" \
  "$ui/companion_test.c" "$firmware/main/companion_presentation.c" \
  "$firmware/main"/lv_font_islet_sc_{20,28}.c "$build/lib/liblvgl.a" -lz -o "$build/ui-test"
for direction in landscape portrait; do
  "$build/ui-test" "$direction"
done
