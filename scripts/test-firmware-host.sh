#!/usr/bin/env bash
set -euo pipefail

firmware="$(dirname -- "$0")/../firmware/esp32-p4-companion"
main="$firmware/main"
tmp_root=$(cd -- "${TMPDIR:-/tmp}" && pwd -P)
build_dir=$(mktemp -d "${tmp_root%/}/islet-firmware-tests.XXXXXXXX")
if [[ "$build_dir" != "${tmp_root%/}"/islet-firmware-tests.???????? || ! -d "$build_dir" || -L "$build_dir" ]]; then
  printf '无效的测试临时目录：%s\n' "$build_dir" >&2
  exit 1
fi
cleanup() {
  rm -f -- "$build_dir/device_frames" "$build_dir/device_snapshot" \
    "$build_dir/device_receiver" "$build_dir/snapshot_demo" +    "$build_dir/companion_ota" "$build_dir/companion_presentation"
  rmdir -- "$build_dir"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

flags=(-std=c11 -Wall -Wextra -Werror -Wconversion -pedantic -O1)
if [[ "${ISLET_TEST_UBSAN:-0}" == 1 ]]; then
  flags+=(-fsanitize=undefined -fno-sanitize-recover=all)
fi

run_test() {
  local name=$1
  shift
  "${CC:-cc}" "${flags[@]}" -I "$main" "$@" \
    "$firmware/tests/${name}_test.c" -o "$build_dir/$name"
  "$build_dir/$name"
  printf '%s：通过\n' "$name"
}

frames=("$main/device_frames.c")
snapshot=("${frames[@]}" "$main/device_snapshot.c")
receiver=("${snapshot[@]}" "$main/device_receiver.c")
run_test device_frames "${frames[@]}"
run_test device_snapshot "${snapshot[@]}"
run_test device_receiver "${receiver[@]}"
run_test snapshot_demo "${receiver[@]}" "$main/snapshot_demo.c"
run_test companion_ota "$main/companion_ota.c"
run_test companion_presentation "$main/companion_presentation.c"
