import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

// Native bundles only. The hook needs to match the desktop executable's target.
const options = process.argv.slice(2);
if (options.some((option) => /^(-t($|[^-])|--target($|=))/.test(option)) || options.includes('--')) {
  throw new Error('此脚本只支持本机架构打包，不接受 --target 或额外 Cargo 参数。');
}
const debug = options.includes('--debug') || options.includes('-d');
const target = execFileSync('rustc', ['--print', 'host-tuple'], { encoding: 'utf8' }).trim();
const root = fileURLToPath(new URL('../', import.meta.url));
const desktop = join(root, 'apps/desktop');
const ext = process.platform === 'win32' ? '.exe' : '';
const stage = join(desktop, 'src-tauri/binaries');

const cargoArgs = ['build', '--locked', '-p', 'islet-hook', '--target', target];
if (!debug) cargoArgs.push('--release');
execFileSync('cargo', cargoArgs, { cwd: root, stdio: 'inherit' });
const { target_directory: targetDir } = JSON.parse(execFileSync(
  'cargo', ['metadata', '--locked', '--no-deps', '--format-version', '1'],
  { cwd: root, encoding: 'utf8' },
));
mkdirSync(stage, { recursive: true });
copyFileSync(join(targetDir, target, debug ? 'debug' : 'release', `islet-hook${ext}`),
  join(stage, `islet-hook-${target}${ext}`));

const overlay = JSON.stringify({ bundle: { externalBin: ['binaries/islet-hook'] } });
execFileSync(process.execPath, [join(desktop, 'node_modules/@tauri-apps/cli/tauri.js'),
  'build', ...options, '--config', overlay, '--target', target, '--', '--locked'],
{ cwd: desktop, stdio: 'inherit' });
