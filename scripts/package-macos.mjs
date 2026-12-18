import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

// Build a native .app, then make a DMG without invoking Finder or AppleScript.
if (process.platform !== 'darwin') throw new Error('macOS 打包须在 macOS 上运行。');
const root = fileURLToPath(new URL('../', import.meta.url));
const desktop = join(root, 'apps/desktop');
const { version, productName } = JSON.parse(readFileSync(join(desktop, 'src-tauri/tauri.conf.json'), 'utf8'));
const target = execFileSync('rustc', ['--print', 'host-tuple'], { encoding: 'utf8' }).trim();
const arch = { 'aarch64-apple-darwin': 'arm64', 'x86_64-apple-darwin': 'x64' }[target];
if (!arch) throw new Error(`未支持的 macOS Rust 目标：${target}`);

execFileSync(process.execPath, [join(root, 'scripts/bundle.mjs'),
  '--bundles', 'app', '--ci', '--no-sign'], { cwd: root, stdio: 'inherit' });
const { target_directory: targetDir } = JSON.parse(execFileSync(
  'cargo', ['metadata', '--locked', '--no-deps', '--format-version', '1'],
  { cwd: root, encoding: 'utf8' },
));
const app = `${productName}.app`;
const bundle = join(targetDir, target, 'release/bundle/macos', app);
const outDir = join(root, 'release');
const file = `Islet-Pet-${version}-macOS-${arch}.dmg`;
const dmg = join(outDir, file);
mkdirSync(outDir, { recursive: true });

const staging = mkdtempSync(join(tmpdir(), 'islet-pet-dmg-'));
try {
  const stagedApp = join(staging, app);
  execFileSync('/usr/bin/ditto', [bundle, stagedApp]);
  // Sign inside out, after Tauri has placed the sidecar and resources in the bundle.
  for (const path of [join(stagedApp, 'Contents/MacOS/islet-hook'), stagedApp]) {
    execFileSync('/usr/bin/codesign', ['--force', '--sign', '-', path], { stdio: 'inherit' });
  }
  execFileSync('/usr/bin/codesign', ['--verify', '--deep', '--strict', stagedApp], { stdio: 'inherit' });
  symlinkSync('/Applications', join(staging, 'Applications'));
  execFileSync('/usr/bin/hdiutil', ['create', '-ov', '-volname', productName,
    '-srcfolder', staging, '-format', 'UDZO', dmg], { stdio: 'inherit' });
  execFileSync('/usr/bin/hdiutil', ['verify', dmg], { stdio: 'inherit' });
  writeFileSync(`${dmg}.sha256`, execFileSync('/usr/bin/shasum', ['-a', '256', file],
    { cwd: outDir, encoding: 'utf8' }));
} finally {
  // `staging` is the absolute directory created by mkdtempSync above.
  rmSync(staging, { recursive: true, force: true });
}
