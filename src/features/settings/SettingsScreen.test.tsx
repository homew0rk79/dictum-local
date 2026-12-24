// @vitest-environment jsdom

import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { defaultSettings } from "../../lib/defaults";
import type { AppSettings } from "../../lib/types";
import { SettingsScreen } from "./SettingsScreen";

const save = vi.hoisted(() => vi.fn(async (_settings: AppSettings) => {}));
vi.mock("./api", async original => ({ ...await original<typeof import("./api")>(), save }));

afterEach(() => { cleanup(); save.mockClear(); });

function show(live: boolean, polish: boolean) {
  render(<SettingsScreen devices={[]} theme="auto" onTheme={vi.fn()} onSaved={vi.fn()} initial={{
    ...defaultSettings,
    realtime: { ...defaultSettings.realtime, enabled: live },
    liveCleanup: { ...defaultSettings.liveCleanup, enabled: polish, pasteAtEnd: polish },
  }} />);
  return screen.getByRole("switch", { name: "Escribir el borrador mientras hablo" });
}

it("saves the choice to type the Live draft before local cleanup", async () => {
  const draft = show(true, true);
  expect(draft).not.toBeChecked();
  fireEvent.click(draft);
  expect(draft).toBeChecked();
  fireEvent.click(screen.getByRole("button", { name: "Guardar ajustes" }));
  await waitFor(() => expect(save).toHaveBeenCalledOnce());
  expect(save.mock.calls[0][0].liveCleanup).toMatchObject({ enabled: true, pasteAtEnd: true, inlineDraft: true });
});

it("shows what Live does when the choice does not apply", () => {
  const withoutPolish = show(true, false);
  expect(withoutPolish).toBeChecked();
  expect(withoutPolish).toBeDisabled();
  cleanup();
  const withoutLive = show(false, true);
  expect(withoutLive).not.toBeChecked();
  expect(withoutLive).toBeDisabled();
});
