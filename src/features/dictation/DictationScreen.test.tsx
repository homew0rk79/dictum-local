// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { defaultSettings } from "../../lib/defaults";
import { DictationScreen } from "./DictationScreen";
import * as api from "./api";

vi.mock("./api", () => ({
  getLastDictation: vi.fn(async () => null),
  listenLastDictation: vi.fn(async () => vi.fn()),
  listenDictation: vi.fn(async () => vi.fn()),
  listLocalModels: vi.fn(async () => []),
  copyText: vi.fn(async () => {}),
  saveTerm: vi.fn(async () => {}),
}));
afterEach(() => { cleanup(); vi.clearAllMocks(); });

it("shows an empty state until a dictation arrives and copies its final text", async () => {
  render(<DictationScreen settings={defaultSettings} onVocabularySaved={vi.fn()} />);
  expect(screen.getByText("Tu último dictado aparecerá aquí.")).toBeVisible();
  expect(screen.queryByRole("button", { name: /Añadir término/ })).toBeNull();
  await act(async () => vi.mocked(api.listenLastDictation).mock.calls[0][0](last));
  expect(screen.getByText(last.raw)).toBeVisible();
  expect(screen.getByText(last.finalText)).toBeVisible();
  expect(screen.getByText("cloud code → Claude Code")).toBeVisible();
  expect(screen.getByText("Texto pulido")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Copiar texto final" }));
  expect(api.copyText).toHaveBeenCalledWith(last.finalText);
});

const last = {
  raw: "abre cloud code", corrected: "abre Claude Code", finalText: "Abre Claude Code.",
  polished: true, inserted: true, at: 1, applied: [{ from: "cloud code", to: "Claude Code", start: 5, end: 15 }],
};

it("prefills a term from Inicio and leaves the draft open when Rust reports a collision", async () => {
  const onVocabularySaved = vi.fn();
  vi.mocked(api.getLastDictation).mockResolvedValueOnce(last);
  vi.mocked(api.saveTerm).mockRejectedValueOnce({ code: "VariantTaken" });
  render(<DictationScreen settings={defaultSettings} onVocabularySaved={onVocabularySaved} />);
  fireEvent.click(await screen.findByRole("button", { name: /Añadir término/ }));
  expect(screen.getByLabelText("Suena como")).toHaveValue("cloud code");
  expect(screen.getByLabelText("Término")).toHaveValue("Claude Code");
  fireEvent.click(screen.getByRole("button", { name: "Guardar término" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Ya existe un término o una variante con ese texto.");
  expect(screen.getByRole("dialog")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Guardar término" }));
  expect(await screen.findByText("Término guardado.")).toBeVisible();
  expect(api.saveTerm).toHaveBeenLastCalledWith("Claude Code", "cloud code");
  expect(onVocabularySaved).toHaveBeenCalledOnce();
  expect(screen.queryByRole("dialog")).toBeNull();
});
