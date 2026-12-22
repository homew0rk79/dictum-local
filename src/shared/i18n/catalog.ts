type Locale = "es" | "en";
export type Language = Locale | "auto";

export const catalog = {
  "nav.home": { es: "Inicio", en: "Home" },
  "nav.vocabulary": { es: "Vocabulario", en: "Vocabulary" },
  "nav.models": { es: "Modelos", en: "Models" },
  "nav.settings": { es: "Ajustes", en: "Settings" },
  "nav.label": { es: "Navegación principal", en: "Main navigation" },
  "language.label": { es: "Idioma de la interfaz", en: "Interface language" },
  "language.auto": { es: "Idioma del sistema", en: "System language" },
  "startup.error": { es: "No se pudo iniciar Dictum", en: "Dictum couldn't start" },
  "startup.retry": { es: "Reintentar", en: "Retry" },
  "setup.prompt": { es: "Completa la configuración con un dictado de prueba.", en: "Finish setup with a successful test dictation." },
  "setup.resume": { es: "Completar configuración", en: "Finish setup" },
} as const satisfies Record<string, Record<Locale, string>>;

export type Key = keyof typeof catalog;

export function resolveLocale(language: string = "es", browser = globalThis.navigator?.language ?? ""): Locale {
  return language === "en" || (language === "auto" && browser.toLowerCase().startsWith("en")) ? "en" : "es";
}

export function translate(locale: Locale, key: Key, vars: Record<string, string | number> = {}): string {
  return catalog[key][locale].replace(/\{(\w+)\}/g, (token, name: string) => String(vars[name] ?? token));
}
