import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const config = JSON.parse(readFileSync(join(root, 'apps/desktop/src-tauri/tauri.conf.json'), 'utf8'));
const version = config.version;
if (!config.plugins.updater.requireSignedVersion || !config.plugins.updater.pubkey) throw new Error('必须配置版本绑定和更新公钥。');
const tag = `v${version}`;
if (process.env.GITHUB_REF_NAME && process.env.GITHUB_REF_NAME !== tag) throw new Error('发布标签和应用版本不一致。');
const base = `https://github.com/DPCau/islet-pet/releases/download/${tag}`;
const archive = `Islet-Pet_${version}_aarch64.app.tar.gz`;
const signaturePath = join(root, 'release', `${archive}.sig`);
if (!existsSync(signaturePath)) throw new Error(`找不到 updater 签名文件：${signaturePath}`);
const signature = readFileSync(signaturePath, 'utf8').trim();
if (!signature || !existsSync(join(root, 'release', archive))) throw new Error('缺少更新归档或签名。');
const manifest = {
  version,
  notes: `Islet Pet ${version} ARM64 更新`,
  pub_date: new Date().toISOString(),
  platforms: {
    'darwin-aarch64': {
      signature,
      url: `${base}/${archive}`,
    },
  },
};
const releaseDir = join(root, 'release');
writeFileSync(join(releaseDir, 'latest.json'), JSON.stringify(manifest, null, 2) + '\n');
console.log('已生成此标签对应的 release/latest.json');
