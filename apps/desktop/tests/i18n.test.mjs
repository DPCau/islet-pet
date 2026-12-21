import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { createTranslator, resolveSystemLanguage, translateDiagnostic } from "../src/lib/i18n.ts";

const languages = ["en", "zh-TW", "ja"];
const catalogs = languages.map(language => JSON.parse(readFileSync(new URL(
  '../src/lib/locales/' + language + '.json', import.meta.url), 'utf8')));

test("system language lookup uses preferred supported language and Chinese script precedence", () => {
  for (const [tag, expected] of Object.entries({
    'en-US':'en', 'ja-JP':'ja', 'zh-Hans':'zh-CN', 'zh-CN':'zh-CN', 'zh-SG':'zh-CN',
    'zh':'zh-CN', 'zh-Hant':'zh-TW', 'zh-TW':'zh-TW', 'zh_HK':'zh-TW', 'zh-MO':'zh-TW',
    'zh-Hans-HK':'zh-CN', 'zh-Hant-CN':'zh-TW',
  })) assert.equal(resolveSystemLanguage([tag]), expected, tag);
  assert.equal(resolveSystemLanguage(['fr-FR','ja-JP','zh-CN']), 'ja');
  assert.equal(resolveSystemLanguage(['fr-FR']), 'en');
  assert.equal(resolveSystemLanguage([]), 'en');
});

test("all catalogs have the same complete nonempty entries and placeholders", () => {
  const placeholders = text => [...text.matchAll(/\{\d+\}/g)].map(match => match[0]).sort();
  for (const catalog of catalogs) {
    assert.deepEqual(Object.keys(catalog).sort(), Object.keys(catalogs[0]).sort());
    for (const [key, value] of Object.entries(catalog)) {
      assert.ok(value.trim(), key);
      assert.deepEqual(placeholders(value), placeholders(key), key);
    }
  }
});

test("translation and interpolation keep external arguments unchanged", () => {
  assert.equal(createTranslator('en')('应用语言'), 'App language');
  assert.equal(createTranslator('zh-CN')('应用语言'), '应用语言');
  assert.equal(createTranslator('zh-TW')('应用语言'), '應用程式語言');
  assert.equal(createTranslator('ja')('应用语言'), 'アプリの言語');
  assert.equal(createTranslator('en')('提交选择（{0}）', 2), 'Submit selection (2)');
  assert.equal(createTranslator('ja')('打开{0}', '任务完成 {0}'), '任务完成 {0} を開く');
});

test("every application translation literal in the UI has a catalog entry", () => {
  const root = new URL('../src/', import.meta.url);
  const paths = [
    'windows/AppearanceSettings.tsx', 'windows/Settings.tsx', 'windows/DeviceSettings.tsx',
    'windows/Island.tsx', 'windows/Pet.tsx', 'windows/UpdateSettings.tsx',
    'components/InteractionCard.tsx', 'lib/interactionDraft.ts', 'lib/deviceFirmware.ts',
  ];
  for (const path of paths) {
    const source = readFileSync(new URL(path, root), 'utf8');
    for (const [, key] of source.matchAll(/\bt\("([^"\n]+)"/g)) {
      assert.ok(Object.hasOwn(catalogs[0], key), path + ': ' + key);
    }
  }
});

test("local diagnostic templates retain raw path and error details", () => {
  const t = createTranslator('en');
  assert.equal(translateDiagnostic(t, '无法创建宠物目录：/tmp/原始目录'), 'Cannot create pet directory: /tmp/原始目录');
  assert.equal(translateDiagnostic(t, 'unknown external error'), 'unknown external error');
});
