import { createContext, useContext, useEffect, type ReactNode } from "react";
import { resolveLocale, translate, type Key } from "./catalog";

export const LocaleContext = createContext(resolveLocale());

export function I18nProvider({ language, children }: { language: string; children: ReactNode }) {
  const locale = resolveLocale(language);
  useEffect(() => { document.documentElement.lang = locale; }, [locale]);
  return <LocaleContext.Provider value={locale}>{children}</LocaleContext.Provider>;
}

export function useT(language?: string) {
  const current = useContext(LocaleContext);
  const locale = language === undefined ? current : resolveLocale(language);
  return (key: Key, vars?: Record<string, string | number>) => translate(locale, key, vars);
}
