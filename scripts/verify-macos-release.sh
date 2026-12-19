#!/usr/bin/env bash
# Read-only packaging checks. Only temporary copies are installed by the Rust test.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(node -p 'require("./apps/desktop/src-tauri/tauri.conf.json").version')
name="Islet-Pet-$version-macOS-arm64"
(cd release && shasum -a 256 -c "$name.pkg.sha256" && shasum -a 256 -c "$name.dmg.sha256")
work=$(mktemp -d "${TMPDIR:-/tmp}/IsletPet.XXXXXXXX")
mount="$work/mount"
cleanup() {
  if [[ -n "$mounted" ]]; then hdiutil detach -quiet "$mount" || return 1; fi
  rm -rf "$work"
}
mounted=''
trap cleanup EXIT
pkgutil --expand-full "release/$name.pkg" "$work/pkg"
grep -q 'install-location="/Applications"' "$work/pkg/PackageInfo"
grep -q 'relocatable="false"' "$work/pkg/PackageInfo"
mkdir -p "$mount" "$work/archive"
hdiutil verify -quiet "release/$name.dmg"
hdiutil attach -quiet -readonly -nobrowse -noautoopen -mountpoint "$mount" "release/$name.dmg"
mounted=yes
[[ $(readlink "$mount/Applications") == /Applications ]]
tar -xzf "release/Islet-Pet_${version}_aarch64.app.tar.gz" -C "$work/archive"
for parent in "$work/pkg/Payload" "$mount" "$work/archive"; do
  app="$parent/Islet Pet.app"
  [[ $(plutil -extract CFBundleShortVersionString raw -o - "$app/Contents/Info.plist") == "$version" ]]
  [[ $(plutil -extract CFBundleIdentifier raw -o - "$app/Contents/Info.plist") == dev.isletpet.desktop ]]
  codesign --verify --strict --deep "$app"
  for tool in islet-pet-desktop islet-hook; do
    executable="$app/Contents/MacOS/$tool"
    [[ -x "$executable" && $(lipo -archs "$executable") == arm64 ]]
    codesign --verify --strict "$executable"
  done
  diff -qr "$work/pkg/Payload/Islet Pet.app" "$app"
done
cargo test --locked -p islet-pet-desktop --lib updates::release_tests::verify_release -- --ignored --exact
