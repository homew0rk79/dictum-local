// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { listen } from "@tauri-apps/api/event";
import { afterEach, expect, it, vi } from "vitest";
import { defaultSettings } from "../../lib/defaults";
import { I18nProvider } from "../../shared/i18n/I18nProvider";
import { ModelsScreen } from "./ModelsScreen";

vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn().mockResolvedValue(() => {}) }));
afterEach(() => { cleanup(); vi.unstubAllGlobals(); vi.clearAllMocks(); });
const row = (name: string) => within(screen.getByText(name, { selector: "strong" }).closest("article")!);

function setup(active = "parakeet-v3") {
  const catalog = [false, true].map(installed => ({
    model: { id: installed ? "parakeet-v3" : "whisper-base", name: installed ? "Parakeet V3" : "Whisper Base", size: 100, live: false },
    installed, downloaded: 0, downloading: false,
  }));
  const invoke = vi.fn(async (command: string): Promise<unknown> => {
    if (command === "list_local_models") return catalog;
  });
  const updated = { ...defaultSettings, model: active };
  const onSelected = vi.fn();
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  render(<I18nProvider language="en"><ModelsScreen settings={updated} onSelected={onSelected} /></I18nProvider>);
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
  fireEvent.change(screen.getByLabelText("Model package path"), { target: { value: "C:/Models/ggml-base.bin" } });
  fireEvent.click(screen.getByRole("button", { name: "Verify and import" }));
  const select = await row("Whisper Base").findByRole("button", { name: "Use model" });
  await waitFor(() => expect(select).toBeEnabled());
  invoke.mockResolvedValueOnce({ ...defaultSettings, model: "whisper-base" });
  fireEvent.click(select);
  expect(invoke).toHaveBeenCalledWith("import_local_model", { id: "whisper-base", path: "C:/Models/ggml-base.bin" }, undefined);
  expect(invoke).toHaveBeenCalledWith("select_model", { id: "whisper-base" }, undefined);
  await waitFor(() => expect(onSelected).toHaveBeenCalledWith(expect.objectContaining({ model: "whisper-base" })));
});

it("prompts for a missing active model and allows downloading it", async () => {
  setup("whisper-base");
  expect(await screen.findByText("Install the selected model or choose another.")).toBeVisible();
  expect(row("Whisper Base").getByRole("button", { name: "Download" })).toBeEnabled();
});
