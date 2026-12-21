import en from "./locales/en.json" with { type: "json" };
import tw from "./locales/zh-TW.json" with { type: "json" };
import ja from "./locales/ja.json" with { type: "json" };
import type { Locale } from "./types";

export type Translator = (key: string, ...args: (string | number)[]) => string;
const catalogs: Record<Locale, Readonly<Record<string, string>>> = { en, "zh-TW": tw, ja, "zh-CN": {} };

export function resolveSystemLanguage(tags: readonly string[]): Locale {
  for (const tag of tags) {
    const [language, ...subtags] = tag.toLowerCase().replaceAll("_", "-").split(/[-.@]/);
    if (language === "en" || language === "ja") return language;
    if (language === "zh") {
      return subtags.includes("hant") || (!subtags.includes("hans") && subtags.some((s) => ["tw", "hk", "mo"].includes(s))) ? "zh-TW" : "zh-CN";
    }
  }
  return "en";
}

export function createTranslator(locale: Locale): Translator {
  const catalog = catalogs[locale] ?? catalogs.en;
  return (key, ...args) => {
    const template = Object.prototype.hasOwnProperty.call(catalog, key) ? catalog[key] : key;
    return args.length ? template.replace(/\{(\d+)\}/g, (match, index) => args[Number(index)] === undefined ? match : String(args[Number(index)])) : template;
  };
}

/** Local diagnostic templates with dynamic fields; raw OS and host details are preserved. */
export function translateDiagnostic(t: Translator, value: string): string {
  const direct = t(value);
  if (direct !== value) return direct;
  const templates: [RegExp, string][] = [
    [/^Codex CLI (.+) 已识别全部 (\d+) 个测试条目。实际授权请在 \/hooks 确认。$/, "Codex CLI {0} 已识别全部 {1} 个测试条目。实际授权请在 /hooks 确认。"],
    [/^Codex CLI (.+) 未完整加载测试条目，请检查版本及 Hook 策略。$/, "Codex CLI {0} 未完整加载测试条目，请检查版本及 Hook 策略。"],
    [/^桌面版 (.+)$/, "桌面版 {0}"],
    [/^设备链路参数无效，未建立同步：(.*)$/s, "设备链路参数无效，未建立同步：{0}"],
    [/^无法创建宠物目录：(.*)$/s, "无法创建宠物目录：{0}"],
    [/^更新失败，原应用已保存在 (.*)。请手动恢复或使用 PKG。$/s, "更新失败，原应用已保存在 {0}。请手动恢复或使用 PKG。"],
    [/^未知宿主：(.*)$/s, "未知宿主：{0}"],
    [/^未检测到 (.*)，无法写入 hook。请先安装并启动一次宿主。$/s, "未检测到 {0}，无法写入 hook。请先安装并启动一次宿主。"],
    [/^无法访问配置文件 (.*)（(.*)）$/s, "无法访问配置文件 {0}（{1}）"],
  ];
  for (const [pattern, template] of templates) {
    const match = value.match(pattern);
    if (match) return t(template, ...match.slice(1));
  }
  return value;
}
