// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { I18nProvider } from "../../shared/i18n/I18nProvider";
import { VocabularyScreen } from "./VocabularyScreen";

const entry = { id: 3, term: "Claude Code", variants: ["cloud code"], note: "Editor", enabled: true, contextual: false };

function setup(language = "es") {
  const invoke = vi.fn().mockResolvedValueOnce([entry]);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  render(<I18nProvider language={language}><VocabularyScreen /></I18nProvider>);
  return invoke;
}

const button = (name: string) => screen.getByRole("button", { name });
const field = (name: string) => screen.getByLabelText(name, { selector: "input, textarea" });
const fill = (name: string, value: string) => fireEvent.change(field(name), { target: { value } });

afterEach(() => { cleanup(); vi.unstubAllGlobals(); });

it("searches by variant and note, then toggles, edits and deletes a saved term", async () => {
  const invoke = setup();
  expect(await screen.findByText("cloud code")).toBeVisible();
  for (const query of ["cloud", "editor", "missing"]) {
    fill("Buscar términos", query);
    expect(!!screen.queryByText("Claude Code")).toBe(query !== "missing");
  }
  fill("Buscar términos", "");
  invoke.mockResolvedValueOnce(undefined);
  fireEvent.click(screen.getByRole("switch", { name: "Claude Code" }));
  expect(await screen.findByRole("switch", { name: "Claude Code", checked: false })).toBeVisible();
  expect(invoke).toHaveBeenLastCalledWith("toggle_vocab_entry", { id: 3, enabled: false }, undefined);

  fireEvent.click(button("Editar Claude Code"));
  expect(screen.getByLabelText("Nota")).toHaveValue("Editor");
  fill("Término", "Claude");
  const edited = { ...entry, term: "Claude", enabled: false };
  invoke.mockResolvedValueOnce(edited);
  fireEvent.click(button("Guardar término"));
  expect(await screen.findByText("Claude")).toBeVisible();
  expect(invoke).toHaveBeenLastCalledWith("save_vocab_entry", { draft: edited }, undefined);

  invoke.mockResolvedValueOnce(undefined);
  fireEvent.click(button("Eliminar Claude"));
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Eliminar" }));
  expect(await screen.findByText("Aún no hay términos.")).toBeVisible();
  expect(invoke).toHaveBeenLastCalledWith("delete_vocab_entry", { id: 3 }, undefined);
});

it.each([
  ["es", "Añadir término", "Término", "Suena como", "Guardar término", "VariantTaken", "«cloud code» ya pertenece a «Claude Code»."],
  ["en", "Add term", "Term", "Sounds like", "Save term", "VariantIsTerm", "“cloud code” matches the term “Claude Code”."],
  ["es", "Añadir término", "Término", "Suena como", "Guardar término", "InvalidVariantChars", "Usa solo letras, números, espacios o guiones en las variantes."],
])("keeps the %s draft open on a Rust validation error and saves a corrected draft", async (lang, add, term, variants, save, code, error) => {
  const invoke = setup(lang);
  await screen.findByText("cloud code");
  fireEvent.click(button(add));
  fill(term, "Tauri");
  fill(variants, "cloud code");
  invoke.mockRejectedValueOnce({ code, variant: "cloud code", other: "Claude Code" });
  fireEvent.click(button(save));
  expect(await within(screen.getByRole("dialog")).findByRole("alert")).toHaveTextContent(error);
  expect(field(variants)).toHaveValue("cloud code");

  fill(variants, "taury\ntouri");
  const draft = { term: "Tauri", variants: ["taury", "touri"], note: "", enabled: true, contextual: false };
  invoke.mockResolvedValueOnce({ id: 4, ...draft });
  fireEvent.click(button(save));
  expect(await screen.findByText("Tauri")).toBeVisible();
  expect(invoke).toHaveBeenLastCalledWith("save_vocab_entry", { draft }, undefined);
});

it("saves the contextual toggle, highlights the meaning, and explains a contextual match in Test", async () => {
  const invoke = setup("en");
  await screen.findByText("cloud code");
  fireEvent.click(button("Edit Claude Code"));
  const toggle = screen.getByRole("switch", { name: "Decide from context" });
  expect(toggle).not.toBeChecked();
  expect(toggle).toHaveAccessibleDescription(/polish.*note/i);
  fireEvent.click(toggle);
  expect(toggle).toBeChecked();
  expect(screen.getByPlaceholderText("Meaning, e.g. “AI assistant”")).toHaveValue("Editor");
  const saved = { ...entry, contextual: true };
  invoke.mockResolvedValueOnce(saved);
  fireEvent.click(button("Save term"));
  expect(await screen.findByText("Contextual")).toBeVisible();
  expect(invoke).toHaveBeenLastCalledWith("save_vocab_entry", { draft: saved }, undefined);

  fill("Raw text", "cloud code");
  invoke.mockResolvedValueOnce({ text: "cloud code", applied: [], contextualMatch: true });
  fireEvent.click(button("Test"));
  expect(await screen.findByText(/depends on context/i)).toBeVisible();
  expect(screen.getByRole("status")).not.toHaveTextContent("No corrections were applied.");
});

it("shows the backend preview and clears applied corrections for a new phrase", async () => {
  const invoke = setup();
  await screen.findByText("cloud code");
  fill("Texto crudo", "cloud code");
  invoke.mockResolvedValueOnce({ text: "Claude Code", applied: [{ from: "cloud code", to: "Claude Code", start: 0, end: 10 }] });
  fireEvent.click(button("Probar"));
  expect(await screen.findByText("cloud code → Claude Code")).toBeVisible();
  expect(screen.getByRole("status")).toHaveTextContent("Claude Code");
  expect(invoke).toHaveBeenLastCalledWith("test_vocabulary", { text: "cloud code" }, undefined);

  fill("Texto crudo", "hola");
  expect(screen.queryByText("cloud code → Claude Code")).not.toBeInTheDocument();
  invoke.mockResolvedValueOnce({ text: "hola", applied: [] });
  fireEvent.click(button("Probar"));
  expect(await screen.findByText("No se aplicaron correcciones.")).toBeVisible();
  expect(screen.getByRole("status")).toHaveTextContent("hola");
});
