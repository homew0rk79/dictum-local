// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { listen } from "@tauri-apps/api/event";
import { browserBootstrap } from "../lib/defaults";
import App from "../App";

const defaults = browserBootstrap.settings;
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
  browserBootstrap.settings = defaults;
  localStorage.clear();
  history.replaceState(null, "", "/");
});

it.each([
  ["es-PE", "Dictum no pudo iniciar", "Reintentar"],
  ["en-US", "Dictum couldn't start", "Retry"],
])("localizes bootstrap failure for %s and retries", async (locale, title, retry) => {
  vi.spyOn(navigator, "language", "get").mockReturnValue(locale);
  let bootAttempts = 0;
  const invoke = vi.fn(async (command: string) => {
    if (command === "list_local_models") return [];
    if (command !== "bootstrap") return null;
    if (bootAttempts++ === 0) throw new Error("Audio device unavailable");
    return { ...browserBootstrap, settings: { ...defaults, onboardingComplete: true } };
  });
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  render(<App />);
  expect(await screen.findByRole("heading", { name: title })).toBeVisible();
  expect(screen.getByText("Audio device unavailable")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: retry }));
  expect(await screen.findByRole("heading", { name: "Inicio" })).toBeVisible();
});

it("opens Vocabulary from the Spanish sidebar and moves the active item", async () => {
  browserBootstrap.settings = { ...defaults, onboardingComplete: true };
  render(<App />);
  const home = await screen.findByRole("button", { name: "Inicio", current: "page" });
  fireEvent.click(screen.getByRole("button", { name: "Vocabulario" }));
  expect(screen.getByRole("heading", { name: "Vocabulario" })).toBeVisible();
  expect(screen.getByRole("searchbox", { name: "Buscar términos" })).toBeVisible();
  expect(screen.getByRole("button", { name: "Vocabulario", current: "page" })).toBeVisible();
  expect(home).not.toHaveAttribute("aria-current");
  expect(screen.getByRole("navigation", { name: "Navegación principal" })).not.toHaveTextContent(/Historial|History|Snippets/i);
});

it("loads an English shell in auto mode and opens the existing local model catalog", async () => {
  browserBootstrap.settings = { ...defaults, onboardingComplete: true, uiLanguage: "auto" };
  vi.spyOn(navigator, "language", "get").mockReturnValue("en-US");
  history.replaceState(null, "", "/?preview=home");
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Models" }));
  expect(screen.getByRole("heading", { name: "Models" })).toBeVisible();
  expect(await screen.findByText("Whisper Small", { selector: "strong" })).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Settings" }));
  expect(screen.getByRole("heading", { name: "Settings" })).toBeVisible();
});

it("offers local settings and saves the language and effective Live shortcut", async () => {
  browserBootstrap.settings = { ...defaults, onboardingComplete: true, hotkey: { ...defaults.hotkey, mode: "hold" } };
  const view = render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Ajustes" }));
  expect(screen.getByRole("heading", { name: "Ajustes" })).toBeVisible();
  expect(screen.getByLabelText("Micrófono")).toBeVisible();
  expect(screen.getByRole("meter")).toHaveValue(0);
  expect(screen.getByRole("switch", { name: "Pulido local con Ollama" })).toBeVisible();
  expect(screen.getByRole("main")).not.toHaveTextContent(/Proveedor|Clave API|Sincronización|Historial|Snippets/i);
  fireEvent.click(screen.getByRole("switch", { name: "Modo Live" }));
  await waitFor(() => expect(screen.getByLabelText("Modo del atajo")).toHaveValue("toggle"));
  fireEvent.change(screen.getByLabelText("Tema"), { target: { value: "dark" } });
  fireEvent.change(screen.getByLabelText("Idioma de la interfaz"), { target: { value: "en" } });
  fireEvent.click(screen.getByRole("button", { name: "Guardar ajustes" }));
  expect(await screen.findByRole("heading", { name: "Settings" })).toBeVisible();
  expect(browserBootstrap.settings).toMatchObject({ uiLanguage: "en", hotkey: { mode: "toggle" }, realtime: { enabled: true } });
  view.unmount();
  render(<App />);
  await waitFor(() => expect(screen.getByRole("main").closest("[data-theme]")).toHaveAttribute("data-theme", "dark"));
});

it("opens the wizard on first launch, even with a preview destination", async () => {
  history.replaceState(null, "", "/?preview=settings");
  render(<App />);
  expect(await screen.findByRole("heading", { name: "Configura Dictum" })).toBeVisible();
  expect(screen.queryByRole("navigation", { name: "Navegación principal" })).not.toBeInTheDocument();
});

it("keeps Live off if the local streaming model is missing", async () => {
  const settings = { ...defaults, onboardingComplete: true };
  const invoke = vi.fn(async (command: string) => {
    if (command === "bootstrap") return { ...browserBootstrap, settings };
    if (command === "list_local_models") return [];
    return null;
  });
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Ajustes" }));
  fireEvent.click(screen.getByRole("switch", { name: "Modo Live" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Instala Nemotron en Modelos antes de activar Live.");
  expect(screen.getByRole("switch", { name: "Modo Live" })).not.toBeChecked();
  expect(invoke.mock.calls.some(([command]) => command === "save_settings")).toBe(false);
});

it("downloads and selects a local model, tries dictation and persists completion across launches", async () => {
  let saved = { ...defaults, model: "parakeet-v3" };
  let rejectCompletion = true;
  const row = { installed: false, model: { id: "whisper-base", name: "Whisper Base", size: 140_000_000, live: false } };
  const invoke = vi.fn(async (command: string, args?: { settings: typeof saved }) => {
    if (command === "bootstrap") return { ...browserBootstrap, settings: saved };
    if (command === "list_local_models") return [row];
    if (command === "download_local_model") row.installed = true;
    if (command === "select_model") return saved = { ...saved, model: row.model.id };
    if (command === "check_ollama") return { reachable: false, local_only: null, model_present: false, model: null };
    if (command === "save_settings" && args) {
      if (args.settings.onboardingComplete && rejectCompletion) throw new Error("Save failed");
      saved = args.settings;
    }
    if (command === "stop_recording") {
      vi.mocked(listen).mock.calls.filter(([event]) => event === "dictation:state").forEach(([event, handler]) =>
        handler({ event, id: 1, payload: { phase: "result", text: "First local dictation" } }));
    }
  });
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  const view = render(<App />);
  fireEvent.change(await screen.findByLabelText("Idioma de la interfaz"), { target: { value: "en" } });
  fireEvent.click(await screen.findByRole("button", { name: "Test microphone" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("start_mic_test", { deviceId: null }, undefined));
  act(() => vi.mocked(listen).mock.calls.filter(([event]) => event === "dictation:state").at(-1)?.[1]({
    event: "dictation:state", id: 1, payload: { phase: "listening", level: 0.125 },
  }));
  expect(screen.getByRole("meter")).toHaveValue(1);
  fireEvent.click(screen.getByRole("button", { name: "Continue" }));
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("stop_mic_test", {}, undefined));
  expect(screen.queryByRole("button", { name: "Finish setup" })).not.toBeInTheDocument();
  fireEvent.click(await screen.findByRole("button", { name: "Download" }));
  const useModel = await screen.findByRole("button", { name: "Use model" });
  await waitFor(() => expect(useModel).toBeEnabled());
  fireEvent.click(useModel);
  expect(await screen.findByText(/Ollama isn't responding/)).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Skip Ollama" }));
  expect(screen.getByRole("button", { name: "Finish setup" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Start dictation" }));
  const stop = await screen.findByRole("button", { name: "Stop dictation" });
  await waitFor(() => expect(stop).toBeEnabled());
  fireEvent.click(stop);
  expect(await screen.findByText("First local dictation")).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Finish setup" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Could not complete the action");
  expect(saved.onboardingComplete).toBe(false);
  rejectCompletion = false;
  fireEvent.click(screen.getByRole("button", { name: "Finish setup" }));
  expect(await screen.findByRole("heading", { name: "Home" })).toBeVisible();
  expect(saved).toMatchObject({ onboardingComplete: true, setupVerified: true, uiLanguage: "en",
    model: "whisper-base", liveCleanup: { enabled: false, pasteAtEnd: false } });
  view.unmount();
  render(<App />);
  expect(await screen.findByRole("heading", { name: "Home" })).toBeVisible();
});
