// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { listen } from "@tauri-apps/api/event";
import { afterEach, expect, it, vi } from "vitest";
import { defaultSettings } from "../../lib/defaults";
import { I18nProvider } from "../../shared/i18n/I18nProvider";
import type { OllamaStatus } from "./api";
import { ModelsScreen } from "./ModelsScreen";

vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
afterEach(() => { cleanup(); vi.unstubAllGlobals(); vi.clearAllMocks(); });
const row = (name: string) => within(screen.getByText(name, { selector: "strong" }).closest("article")!);

const cleanupModel = "gemma3:4b";
const ollama = { reachable: true, local_only: true, model_present: false, models: [], model: cleanupModel };

function setup(active = "parakeet-v3", language = "en", status: OllamaStatus = ollama) {
  const catalog = [false, true].map(installed => ({
    model: { id: installed ? "parakeet-v3" : "whisper-base", name: installed ? "Parakeet V3" : "Whisper Base", size: 100, live: false },
    installed, downloaded: 0, downloading: false,
  }));
  const invoke = vi.fn(async (command: string): Promise<unknown> => {
    if (command === "list_local_models") return catalog;
    if (command === "check_ollama") return status;
  });
  const updated = { ...defaultSettings, model: active, liveCleanup: { ...defaultSettings.liveCleanup, model: cleanupModel } };
  const onSelected = vi.fn();
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  render(<I18nProvider language={language}><ModelsScreen settings={updated} onSelected={onSelected} /></I18nProvider>);
  return { catalog, invoke, onSelected };
}

it("shows the active model and a failed download, then imports and selects the model", async () => {
  const { catalog, invoke, onSelected } = setup();
  expect(await screen.findByText("In use")).toBeVisible();
  let rejectDownload!: (error: string) => void;
  invoke.mockImplementationOnce(() => new Promise((_, reject) => { rejectDownload = reject; }));
  fireEvent.click(row("Whisper Base").getByRole("button", { name: "Download" }));
  const [, eventHandler] = vi.mocked(listen).mock.calls[0];
  act(() => eventHandler({ event: "model:progress", id: 1, payload: { id: "whisper-base", downloaded: 42, total: 100, phase: "downloading" } }));
  expect(row("Whisper Base").getByRole("progressbar")).toHaveValue(42);
  await act(async () => rejectDownload("The downloaded model failed verification. Please download it again."));
  expect(await screen.findByText("Model verification failed. Download it again.")).toBeVisible();
  expect(row("Whisper Base").getByRole("button", { name: "Download" })).toBeEnabled();
  invoke.mockImplementationOnce(async () => { catalog[0].installed = true; });
  fireEvent.click(screen.getByText("Import model"));
  fireEvent.change(screen.getByLabelText("Model file or folder path"), { target: { value: "C:/Models/ggml-base.bin" } });
  fireEvent.click(screen.getByRole("button", { name: "Verify and import" }));
  const select = await row("Whisper Base").findByRole("button", { name: "Use model" });
  await waitFor(() => expect(select).toBeEnabled());
  invoke.mockResolvedValueOnce({ ...defaultSettings, model: "whisper-base" });
  fireEvent.click(select);
  expect(invoke).toHaveBeenCalledWith("import_local_model", { id: "whisper-base", path: "C:/Models/ggml-base.bin" }, undefined);
  expect(invoke).toHaveBeenCalledWith("select_model", { id: "whisper-base" }, undefined);
  await waitFor(() => expect(onSelected).toHaveBeenCalledWith(expect.objectContaining({ model: "whisper-base" })));
});

it("lets the user dismiss a missing-model notice and still download the model", async () => {
  setup("whisper-base");
  expect(await screen.findByText("Install the selected model or choose another.")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
  expect(screen.queryByText("Install the selected model or choose another.")).not.toBeInTheDocument();
  expect(row("Whisper Base").getByRole("button", { name: "Download" })).toBeEnabled();
});

it.each([
  ["en", "Import model", "Model file or folder path", "Verify and import", "invalidModelSource",
    "Enter the path to an existing model file or folder on a local drive.", "Use model"],
  ["es", "Importar modelo", "Ruta del archivo o carpeta del modelo", "Verificar e importar", "incompleteModelFolder",
    "La carpeta no contiene todos los archivos necesarios para el modelo seleccionado.", "Usar modelo"],
])("imports an extracted folder and explains validation errors in %s", async (language, summary, label, submit, code, message, useModel) => {
  const { catalog, invoke } = setup(undefined, language);
  catalog.push({ model: { id: "nemotron-streaming", name: "Nemotron", size: 100, live: true },
    installed: false, downloaded: 0, downloading: false });
  fireEvent.click(await screen.findByText(summary));
  fireEvent.change(screen.getByRole("combobox"), { target: { value: "nemotron-streaming" } });
  const path = screen.getByLabelText(label);
  fireEvent.change(path, { target: { value: "C:/Models/Nemotron" } });
  const button = screen.getByRole("button", { name: submit });
  invoke.mockRejectedValueOnce(code);
  fireEvent.click(button);
  expect(await screen.findByRole("alert")).toHaveTextContent(message);
  expect(path).toHaveValue("C:/Models/Nemotron");
  await waitFor(() => expect(button).toBeEnabled());
  invoke.mockImplementationOnce(async () => { catalog[2].installed = true; });
  fireEvent.click(button);
  expect(await row("Nemotron").findByRole("button", { name: useModel })).toBeVisible();
  expect(invoke).toHaveBeenCalledWith("import_local_model", { id: "nemotron-streaming", path: "C:/Models/Nemotron" }, undefined);
  expect(invoke.mock.calls.every(([command]) => command !== "download_local_model")).toBe(true);
});

it("copies the configured model's pull command and shows the model installed after rechecking", async () => {
  const { invoke } = setup();
  expect(await screen.findByText(`ollama pull ${cleanupModel}`)).toBeVisible();
  expect(invoke).toHaveBeenCalledWith("check_ollama", { model: cleanupModel }, undefined);
  fireEvent.click(screen.getByRole("button", { name: "Copy command" }));
  expect(await screen.findByText("Command copied.")).toBeVisible();
  expect(invoke).toHaveBeenCalledWith("copy_text", { text: `ollama pull ${cleanupModel}` }, undefined);

  invoke.mockResolvedValueOnce({ ...ollama, model_present: true, models: [cleanupModel] });
  fireEvent.click(screen.getByRole("button", { name: "Check again" }));
  expect(await screen.findByText(`${cleanupModel} is installed.`)).toBeVisible();
  expect(screen.queryByRole("button", { name: "Copy command" })).not.toBeInTheDocument();
});

it("shows Spanish installation, startup and local-only instructions when Ollama is offline", async () => {
  setup(undefined, "es", { ...ollama, reachable: false, local_only: null });
  const panel = within(screen.getByRole("region", { name: "Ollama" }));
  expect(await panel.findByRole("link", { name: "Descargar Ollama para Windows" }))
    .toHaveAttribute("href", "https://ollama.com/download/windows");
  expect(panel.getByText(/menú Inicio/)).toBeVisible();
  expect(panel.getByText(/OLLAMA_NO_CLOUD=1/)).toBeVisible();
  expect(panel.getByRole("button", { name: "Volver a comprobar" })).toBeEnabled();
});

it.each([false, null])("warns when local-only status is %s even if the model is installed", async local_only => {
  setup(undefined, "en", { ...ollama, local_only, model_present: true, models: [cleanupModel] });
  const panel = within(screen.getByRole("region", { name: "Ollama" }));
  expect(await panel.findByRole("alert")).toHaveTextContent("Local-only mode is not confirmed.");
  expect(panel.getByText(/OLLAMA_NO_CLOUD=1/)).toBeVisible();
  expect(panel.queryByText(`${cleanupModel} is installed.`)).not.toBeInTheDocument();
});

it("offers a retry when checking fails and omits the pull command for an invalid model", async () => {
  const { invoke } = setup();
  await screen.findByText(`ollama pull ${cleanupModel}`);
  const retry = screen.getByRole("button", { name: "Check again" });
  invoke.mockRejectedValueOnce("IPC failure");
  fireEvent.click(retry);
  expect(await screen.findByRole("alert")).toHaveTextContent("Could not check Ollama.");
  invoke.mockResolvedValueOnce({ ...ollama, model: null });
  fireEvent.click(retry);
  expect(await screen.findByRole("alert")).toHaveTextContent("The configured cleanup model is not a valid local Ollama model.");
  expect(screen.queryByRole("button", { name: "Copy command" })).not.toBeInTheDocument();
});
