/** Validate localized public Markdown, local links, headings and screenshot references. */
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, resolve, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const locales = ['zh-CN', 'en', 'zh-TW', 'ja'];
const version = JSON.parse(readFileSync(resolve(root, 'apps/desktop/src-tauri/tauri.conf.json'), 'utf8')).version;
const examples = ['README', 'docs/desktop-guide', 'docs/architecture', 'docs/device-protocol', 'docs/pet-format',
  'firmware/esp32-p4-companion/README', 'integrations/deepseek-harness/README', 'docs/releases/v' + version];
const groups = examples.map(base => locales.map(lang => base + (lang === 'zh-CN' ? '' : '.' + lang) + '.md'));
const files = new Map(groups.flatMap(group => group.map((name, i) => [resolve(root, name), locales[i]])));
const read = path => readFileSync(path, 'utf8');
function prose(source) {
  let fence = '';
  return source.split('\n').filter(line => {
    const start = line.trimStart().match(/^(\x60{3,}|~{3,})/);
    if (start) {
      if (!fence) fence = start[1];
      else if (start[1][0] === fence[0] && start[1].length >= fence.length) fence = '';
      return false;
    }
    return !fence;
  }).join('\n');
}
function headings(path) {
  const ids = new Set();
  for (const line of prose(read(path)).split('\n')) {
    const heading = line.match(/^#{1,6}\s+(.+?)\s*#*$/u);
    if (!heading) continue;
    const base = heading[1].toLowerCase().replace(/ /g, '-').replace(/[^\p{L}\p{N}\p{M}_-]/gu, '');
    let id = base, suffix = 0;
    while (ids.has(id)) id = base + '-' + (++suffix);
    ids.add(id);
  }
  return ids;
}
const issues = [];
let checked = 0;
for (const [path, lang] of files) {
  assert(existsSync(path), 'Missing translated document: ' + path);
  const raw = read(path);
  if (/[\x00-\x08\x0b\x0c\x0e-\x1f]/.test(raw)) issues.push(relative(root,path) + ': control character');
  const body = prose(raw);
  const label = relative(root, path);
  const group = groups.find(g => g.includes(label));
  const switcher = raw.split('\n')[2];
  for (const name of group) {
    const target = resolve(root,name);
    if (target !== path && !switcher.includes('](' + relative(dirname(path),target) + ')')) issues.push(label + ': missing language link to ' + name);
  }
  for (const m of body.matchAll(/\]\(([^)]+)\)|\bsrc="([^"]+)"/g)) {
    const href = m[1] ?? m[2];
    if (/^(?:https?:|mailto:)/i.test(href)) continue;
    const [link, fragment] = href.split('#');
    const target = link ? resolve(dirname(path), decodeURIComponent(link)) : path;
    checked++;
    if (!existsSync(target)) { issues.push(label + ': missing ' + href); continue; }
    if (fragment && target.endsWith('.md') && !headings(target).has(decodeURIComponent(fragment))) issues.push(label + ': missing heading ' + href);
    if (files.has(target) && files.get(target) !== lang && !group.includes(relative(root,target))) issues.push(label + ': cross-language content link ' + href);
    if (target.endsWith('.png') && target.startsWith(resolve(root,'docs/assets') + '/')) {
      const rel = relative(resolve(root,'docs/assets'),target);
      const expected = lang === 'zh-CN' ? !rel.includes('/') : rel.startsWith(lang+'/');
      if (!expected) issues.push(label + ': wrong screenshot language ' + href);
    }
  }
}
assert.deepEqual(issues, []);
console.log('Validated ' + files.size + ' localized documents, ' + checked + ' local links, anchors and image references.');
