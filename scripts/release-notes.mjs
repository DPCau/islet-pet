// GitHub release bodies are not hosted at the Markdown file's repository path.
// Resolve the language switcher and guide links against the immutable version tag.
import { readFileSync } from 'node:fs';
import { posix } from 'node:path';
import { fileURLToPath } from 'node:url';

const tag = process.argv[2];
if (!/^v[0-9]+[.][0-9]+[.][0-9]+(?:-[0-9A-Za-z.-]+)?$/.test(tag ?? '')) {
  throw new Error('Expected a release version tag');
}
const filename = 'docs/releases/' + tag + '.md';
const root = fileURLToPath(new URL('../', import.meta.url));
const notes = readFileSync(posix.join(root, filename), 'utf8');
const base = 'https://github.com/DPCau/islet-pet/blob/' + encodeURIComponent(tag) + '/';
process.stdout.write(notes.replace(/\]\(([^)]+)\)/g, (all, href) => {
  if (/^(?:[a-z][a-z0-9+.-]*:|#|\/)/i.test(href)) return all;
  return '](' + base + posix.normalize(posix.join(posix.dirname(filename), href)) + ')';
}));
