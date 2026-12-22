// @vitest-environment jsdom
import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { browserBootstrap } from "../lib/defaults";
import App from "../App";

const defaultLanguage = browserBootstrap.settings.uiLanguage;

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  browserBootstrap.settings.uiLanguage = defaultLanguage;
  history.replaceState(null, "", "/");
});

it("opens Vocabulary from the Spanish sidebar and moves the active item", async () => {
  history.replaceState(null, "", "/?preview=home");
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
  browserBootstrap.settings.uiLanguage = "auto";
  vi.spyOn(navigator, "language", "get").mockReturnValue("en-US");
  history.replaceState(null, "", "/?preview=home");
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Models" }));
  expect(screen.getByRole("heading", { name: "Models" })).toBeVisible();
  expect(await screen.findByText("Whisper Small", { selector: "strong" })).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Settings" }));
  expect(screen.getByRole("heading", { name: "Settings" })).toBeVisible();
});
