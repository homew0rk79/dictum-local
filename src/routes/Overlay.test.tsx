// @vitest-environment jsdom

import "@testing-library/jest-dom/vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { DictationState } from "../lib/types";
import Overlay from "./Overlay";

const bridge = vi.hoisted(() => ({
  handler: undefined as ((state: DictationState) => void) | undefined,
}));

vi.mock("../features/dictation/api", () => ({
  listenDictation: async (handler: (state: DictationState) => void) => {
    bridge.handler = handler;
    return () => { bridge.handler = undefined; };
  },
}));

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it.each([
  ["es", "en-US", "Grabando", "Procesando dictado", "Puliendo el texto", "Texto copiado. Pégalo con Ctrl+V."],
  ["en", "es-PE", "Recording", "Processing dictation", "Polishing text", "Text copied. Paste it with Ctrl+V."],
  ["auto", "en-US", "Recording", "Processing dictation", "Polishing text", "Text copied. Paste it with Ctrl+V."],
  [undefined, "fr-FR", "Grabando", "Procesando dictado", "Puliendo el texto", "Texto copiado. Pégalo con Ctrl+V."],
] as const)("uses the saved language %s with system %s", async (uiLanguage, system, recording, processing, polishing, copied) => {
  vi.spyOn(navigator, "language", "get").mockReturnValue(system);
  render(<Overlay />);
  await waitFor(() => expect(bridge.handler).toBeTypeOf("function"));
  act(() => bridge.handler?.({ phase: "listening", recordingStarted: true, uiLanguage }));
  expect(screen.getByRole("status", { name: recording })).toBeVisible();
  act(() => bridge.handler?.({ phase: "transcribing" }));
  expect(screen.getByRole("progressbar", { name: processing })).toBeVisible();
  act(() => bridge.handler?.({ phase: "formatting" }));
  expect(screen.getByRole("progressbar", { name: polishing })).toBeVisible();
  act(() => bridge.handler?.({ phase: "result", statusCode: "copied" }));
  expect(screen.getByRole("status", { name: copied })).toBeVisible();
});

it("shows the Live partial between meter updates without displaying final text", () => {
  const { container } = render(<Overlay />);
  act(() => bridge.handler?.({ phase: "listening", level: 0 }));
  expect(screen.getByRole("status", { name: "Recording" })).toBeInTheDocument();
  const meter = container.querySelector(".voice-meter")!;
  const bars = Array.from(meter.querySelectorAll("i"));
  expect(bars.at(-1)).toHaveStyle({ height: "4px" });

  act(() => bridge.handler?.({ phase: "listening", level: 0.2, text: "Draft in the editor" }));
  expect(bars.at(-1)).toHaveStyle({ height: "34px" });
  expect(screen.getByText("Draft in the editor")).toBeVisible();
  expect(container.querySelector(".signal-audio")).toHaveClass("has-partial");

  act(() => bridge.handler?.({ phase: "listening", level: 0 }));
  expect(screen.getByText("Draft in the editor")).toBeVisible();
  expect(bars.at(-2)).toHaveStyle({ height: "34px" });
  expect(bars.at(-1)).toHaveStyle({ height: "4px" });

  act(() => bridge.handler?.({ phase: "result", text: "Polished in the editor." }));
  expect(screen.queryByText("Draft in the editor")).not.toBeInTheDocument();
  expect(screen.queryByText("Polished in the editor.")).not.toBeInTheDocument();
});

it("keeps recording and translates the Live fallback notice", () => {
  render(<Overlay />);
  act(() => bridge.handler?.({ phase: "listening", recordingStarted: true, uiLanguage: "es" }));
  act(() => bridge.handler?.({ phase: "listening", statusCode: "liveFallback", message: "Local stream stopped" }));
  act(() => bridge.handler?.({ phase: "listening", level: 0.2 }));
  expect(screen.getByRole("status", { name: "Grabando" })).toBeVisible();
  expect(screen.getByText("Live se detuvo. La grabación continúa.")).toBeVisible();
});

it("distinguishes successful polish and failed dictation", () => {
  render(<Overlay />);
  act(() => bridge.handler?.({ phase: "result", polished: true }));
  expect(screen.getByRole("status", { name: "Text polished" })).toBeVisible();
  act(() => bridge.handler?.({ phase: "error", message: "Microphone disconnected" }));
  expect(screen.getByRole("alert", { name: "Could not complete dictation." })).toBeVisible();
  expect(screen.getByText("Microphone disconnected")).toBeVisible();
});

it("keeps time throughout one dictation and starts at zero for the next", () => {
  vi.useFakeTimers();
  render(<Overlay />);
  act(() => bridge.handler?.({ phase: "listening", level: 0 }));
  const timer = () => screen.getByRole("timer", { name: "Elapsed recording time" });
  expect(timer()).toHaveTextContent("0:00.0");

  act(() => vi.advanceTimersByTime(900));
  act(() => bridge.handler?.({ phase: "listening", level: 0.2 }));
  act(() => vi.advanceTimersByTime(300));
  expect(timer()).toHaveTextContent("0:01.2");

  act(() => bridge.handler?.({ phase: "transcribing" }));
  expect(screen.queryByRole("timer")).not.toBeInTheDocument();
  act(() => vi.advanceTimersByTime(1000));
  act(() => bridge.handler?.({ phase: "listening", recordingStarted: true }));
  expect(timer()).toHaveTextContent("0:00.0");
});

it("keeps the same panel in progress and ignores late microphone samples", () => {
  vi.useFakeTimers();
  const { container } = render(<Overlay />);
  act(() => bridge.handler?.({ phase: "listening", recordingStarted: true }));
  const panel = container.querySelector(".dictation-signal");
  expect(panel).toHaveClass("signal-active");

  act(() => bridge.handler?.({ phase: "transcribing" }));
  expect(container.querySelector(".dictation-signal")).toBe(panel);
  expect(panel).toHaveClass("signal-active");
  expect(screen.getByRole("progressbar", { name: "Processing dictation" })).toBeInTheDocument();

  act(() => bridge.handler?.({ phase: "listening", level: 0.4 }));
  expect(screen.getByRole("progressbar", { name: "Processing dictation" })).toBeInTheDocument();

  act(() => bridge.handler?.({ phase: "formatting" }));
  const progress = screen.getByRole("progressbar", { name: "Polishing text" });
  act(() => bridge.handler?.({ phase: "listening", level: 0 }));
  act(() => vi.advanceTimersByTime(15_000));
  expect(screen.getByRole("progressbar", { name: "Polishing text" })).toBe(progress);
  expect(container.querySelector(".dictation-signal")).toBe(panel);
  expect(screen.queryByRole("status", { name: "Recording" })).not.toBeInTheDocument();

  act(() => bridge.handler?.({ phase: "result", text: "Completed dictation." }));
  expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
});
