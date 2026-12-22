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
  "setup.prompt": { es: "Completa la configuración con un dictado de prueba.", en: "Finish setup with a successful test dictation." },
  "setup.resume": { es: "Completar configuración", en: "Finish setup" },
  "dictation.idle": { es: "Listo para dictar", en: "Ready to dictate" },
  "dictation.recording": { es: "Grabando", en: "Recording" },
  "dictation.processing": { es: "Procesando dictado", en: "Processing dictation" },
  "dictation.polishing": { es: "Puliendo el texto", en: "Polishing text" },
  "dictation.start": { es: "Empezar dictado", en: "Start dictation" },
  "dictation.stop": { es: "Detener dictado", en: "Stop dictation" },
  "dictation.shortcut": { es: "Atajo", en: "Shortcut" },
  "dictation.hold": { es: "Mantener pulsado", en: "Hold to record" },
  "dictation.toggle": { es: "Alternar grabación", en: "Toggle recording" },
  "dictation.doubleTap": { es: "Doble toque en Mayús derecha", en: "Double-tap right Shift" },
  "dictation.engine": { es: "Motor activo", en: "Active engine" },
  "dictation.live": { es: "En vivo", en: "Live" },
  "dictation.batch": { es: "Al terminar", en: "After recording" },
  "dictation.installed": { es: "Modelo instalado", en: "Model installed" },
  "dictation.missing": { es: "Modelo sin instalar", en: "Model not installed" },
  "dictation.last": { es: "Último dictado", en: "Last dictation" },
  "dictation.empty": { es: "Tu último dictado aparecerá aquí.", en: "Your last dictation will appear here." },
  "dictation.raw": { es: "Texto crudo", en: "Raw text" },
  "dictation.final": { es: "Texto final", en: "Final text" },
  "dictation.polished": { es: "Texto pulido", en: "Polished text" },
  "dictation.corrections": { es: "Correcciones aplicadas", en: "Applied corrections" },
  "dictation.copy": { es: "Copiar texto final", en: "Copy final text" },
  "dictation.copied": { es: "Texto copiado.", en: "Text copied." },
  "dictation.copyError": { es: "No se pudo copiar el texto.", en: "Could not copy the text." },
  "dictation.loadError": { es: "No se pudo cargar el último dictado.", en: "Could not load the last dictation." },
  "dictation.actionError": { es: "No se pudo completar el dictado.", en: "Could not complete dictation." },
  "dictation.add": { es: "Añadir término al vocabulario", en: "Add term to vocabulary" },
  "dictation.term": { es: "Término", en: "Term" },
  "dictation.variant": { es: "Suena como", en: "Sounds like" },
  "dictation.save": { es: "Guardar término", en: "Save term" },
  "dictation.cancel": { es: "Cancelar", en: "Cancel" },
  "dictation.saved": { es: "Término guardado.", en: "Term saved." },
  "dictation.saveError": { es: "No se pudo guardar el término.", en: "Could not save the term." },
  "dictation.invalidTerm": { es: "Revisa la longitud y los caracteres del término o la variante.", en: "Check the length and characters of the term or variant." },
  "dictation.collision": { es: "Ya existe un término o una variante con ese texto.", en: "A term or variant with that text already exists." },
  "overlay.elapsed": { es: "Tiempo de grabación", en: "Elapsed recording time" },
  "overlay.cancel": { es: "Esc para cancelar", en: "Esc to cancel" },
  "overlay.finished": { es: "Dictado terminado", en: "Dictation finished" },
  "overlay.polished": { es: "Texto pulido", en: "Text polished" },
} as const satisfies Record<string, Record<Locale, string>>;

export type Key = keyof typeof catalog;

export function resolveLocale(language: string = "es", browser = globalThis.navigator?.language ?? ""): Locale {
  return language === "en" || (language === "auto" && browser.toLowerCase().startsWith("en")) ? "en" : "es";
}

export function translate(locale: Locale, key: Key, vars: Record<string, string | number> = {}): string {
  return catalog[key][locale].replace(/\{(\w+)\}/g, (token, name: string) => String(vars[name] ?? token));
}
