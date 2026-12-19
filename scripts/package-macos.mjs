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
const arch = 'arm64';
if (target !== 'aarch64-apple-darwin') throw new Error(`未支持的 macOS Rust 目标：${target}`);

const buildEnv = { ...process.env };
for (const key of Object.keys(buildEnv)) if (key.startsWith('TAURI_SIGNING_')) delete buildEnv[key];
execFileSync(process.execPath, [join(root, 'scripts/bundle.mjs'),
  '--bundles', 'app', '--ci', '--no-sign'], { cwd: root, stdio: 'inherit', env: buildEnv });
const { target_directory: targetDir } = JSON.parse(execFileSync(
  'cargo', ['metadata', '--locked', '--no-deps', '--format-version', '1'],
  { cwd: root, encoding: 'utf8' },
));
const app = `${productName}.app`;
const bundle = join(targetDir, target, 'release/bundle/macos', app);
const outDir = join(root, 'release');
const file = `Islet-Pet-${version}-macOS-${arch}.dmg`;
const pkgFile = `Islet-Pet-${version}-macOS-${arch}.pkg`;
const archiveFile = `Islet-Pet_${version}_aarch64.app.tar.gz`;
const dmg = join(outDir, file);
const pkg = join(outDir, pkgFile);
const archive = join(outDir, archiveFile);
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

  // A PKG installs directly into /Applications and avoids the DMG drag step.
  execFileSync('/usr/bin/pkgbuild', [
    '--component', stagedApp,
    '--install-location', '/Applications',
    pkg,
  ], { stdio: 'inherit' });
  writeFileSync(`${pkg}.sha256`, execFileSync('/usr/bin/shasum', ['-a', '256', pkgFile],
    { cwd: outDir, encoding: 'utf8' }));

  // The updater archive is created after the final ad-hoc signature is applied.
  if (process.env.TAURI_SIGNING_PRIVATE_KEY || process.env.TAURI_SIGNING_PRIVATE_KEY_PATH) {
    execFileSync('/usr/bin/tar', ['-czf', archive, app], { cwd: staging, stdio: 'inherit', env: { ...buildEnv, COPYFILE_DISABLE: '1' } });
    const signer = join(desktop, 'node_modules/@tauri-apps/cli/tauri.js');
    execFileSync(process.execPath, [signer, 'signer', 'sign', '--app-version', version, archive], {
      cwd: root,
      stdio: 'inherit',
      env: process.env,
    });
  }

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
