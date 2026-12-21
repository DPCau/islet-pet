import { createContext, useContext, useEffect, useMemo, type ReactNode } from "react";
import { createTranslator, type Translator } from "./i18n";
import type { Locale } from "./types";
import { useSettings } from "./useSettings";

const LocalizationContext = createContext<{ locale: Locale; t: Translator }>({ locale: "en", t: createTranslator("en") });
export function LocalizationProvider({ children }: { children: ReactNode }) {
  const { settings } = useSettings();
  const locale = settings.language === "system" ? settings.systemLanguage : settings.language;
  const value = useMemo(() => ({ locale, t: createTranslator(locale) }), [locale]);
  useEffect(() => { document.documentElement.lang = locale; }, [locale]);
  return <LocalizationContext.Provider value={value}>{children}</LocalizationContext.Provider>;
}
export function useTranslation() { return useContext(LocalizationContext); }
