import { describe, expect, it } from "vitest";
import { catalog, resolveLocale, translate } from "./catalog";

describe("interface languages", () => {
  it.each([["en-US", "en", "Home"], ["es-PE", "es", "Inicio"], ["fr-FR", "es", "Inicio"]] as const)(
    "translates auto with browser language %s", (browser, locale, label) => {
      expect(translate(resolveLocale("auto", browser), "nav.home")).toBe(label);
      expect(resolveLocale(locale, browser)).toBe(locale);
    },
  );

  it("defaults to Spanish and resolves an existing French preference to Spanish", () => {
    expect(resolveLocale(undefined, "en-US")).toBe("es");
    expect(resolveLocale("fr", "en-US")).toBe("es");
  });

  it("has nonempty ES and EN messages for every key", () => {
    expect(Object.keys(catalog)).toContain("nav.home");
    for (const entry of Object.values(catalog)) {
      expect(Object.keys(entry).sort()).toEqual(["en", "es"]);
      expect(entry.en.trim()).not.toBe("");
      expect(entry.es.trim()).not.toBe("");
    }
  });
});
