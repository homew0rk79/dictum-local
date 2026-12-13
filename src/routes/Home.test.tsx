// @vitest-environment jsdom

import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { defaultSettings } from "../lib/defaults";
import type { AppSettings, LiveCleanupState } from "../lib/types";
import Home from "./Home";

const bridge = vi.hoisted(() => ({
  cleanupListener: undefined as (() => void) | undefined,
  stopListening: vi.fn(),
  getHistory: vi.fn(async () => []),
  listenDictation: vi.fn(async () => () => undefined),
  copyText: vi.fn<(text: string) => Promise<void>>(),
  getLiveCleanup: vi.fn<() => Promise<LiveCleanupState | null>>(),
  listenLiveCleanup: vi.fn<(notify: () => void) => Promise<() => void>>(),
}));

vi.mock("../lib/bridge", () => bridge);

function home(on: boolean, provider = "offline") {
  const settings: AppSettings = {
    ...defaultSettings,
    uiLanguage: "en",
    setupVerified: true,
    realtime: { enabled: true, provider, model: "nemotron-streaming", intonationQuestions: true },
    liveCleanup: { ...defaultSettings.liveCleanup, enabled: on },
  };
  return <Home settings={settings} providers={[]} onSaved={async () => undefined} />;
}

describe("local Live cleanup preview", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    bridge.cleanupListener = undefined;
    bridge.copyText.mockReset().mockResolvedValue(undefined);
    bridge.getLiveCleanup.mockReset().mockResolvedValue(null);
    bridge.listenLiveCleanup.mockReset().mockImplementation(async (notify) => {
      bridge.cleanupListener = notify;
      return bridge.stopListening;
    });
  });
  afterEach(cleanup);

  it("subscribes only when enabled for native Live and copies the preview verbatim on request", async () => {
    const { rerender, unmount } = render(home(false));
    expect(bridge.listenLiveCleanup).not.toHaveBeenCalled();
    rerender(home(true, "local"));
    expect(bridge.listenLiveCleanup).not.toHaveBeenCalled();

    const text = "  Revisa el pull request.\nEjecuta Git status.  ";
    bridge.getLiveCleanup.mockResolvedValueOnce({ status: "pending" });
    rerender(home(true));
    await screen.findByText("Cleaning up your dictation locally…");

    const start = screen.getByRole("button", { name: "Start dictation" });
    start.focus();
    bridge.getLiveCleanup.mockResolvedValueOnce({ status: "ready", text });
    act(() => bridge.cleanupListener?.());
    const copy = await screen.findByRole("button", { name: "Copy cleaned text" });
    expect(screen.getByRole("region", { name: "Cleanup preview" }).querySelector("pre")?.textContent).toBe(text);
    expect(start).toHaveFocus();
    expect(bridge.copyText).not.toHaveBeenCalled();

    fireEvent.click(copy);
    await screen.findByText("Copied");
    expect(bridge.copyText).toHaveBeenCalledExactlyOnceWith(text);
    unmount();
    expect(bridge.stopListening).toHaveBeenCalledTimes(1);
  });

  it("clears the previous result and ignores an older response after invalidation", async () => {
    let resolveStale!: (next: LiveCleanupState) => void;
    bridge.getLiveCleanup.mockResolvedValueOnce({ status: "ready", text: "Previous dictation" });
    bridge.getLiveCleanup.mockReturnValueOnce(new Promise((resolve) => { resolveStale = resolve; }));
    bridge.getLiveCleanup.mockResolvedValueOnce({ status: "unavailable" });
    render(home(true));
    await screen.findByText("Previous dictation");

    act(() => bridge.cleanupListener?.());
    expect(screen.queryByText("Previous dictation")).not.toBeInTheDocument();
    act(() => bridge.cleanupListener?.());
    await screen.findByText(/local cleanup is unavailable/i);
    await act(async () => resolveStale({ status: "ready", text: "Stale correction" }));
    expect(screen.queryByText("Stale correction")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Copy cleaned text" })).not.toBeInTheDocument();

    act(() => bridge.cleanupListener?.());
    await waitFor(() => expect(screen.queryByRole("region", { name: "Cleanup preview" })).not.toBeInTheDocument());
  });

  it("cleans up a listener that finishes registering after unmount", async () => {
    let resolveRegistration!: (unlisten: () => void) => void;
    bridge.listenLiveCleanup.mockReturnValueOnce(new Promise((resolve) => { resolveRegistration = resolve; }));
    const { unmount } = render(home(true));
    unmount();
    await act(async () => resolveRegistration(bridge.stopListening));
    expect(bridge.stopListening).toHaveBeenCalledTimes(1);
    expect(bridge.getLiveCleanup).not.toHaveBeenCalled();
  });

  it("keeps the draft available to copy when local cleanup fails", async () => {
    const text = "Revisa el pull request antes del merge";
    bridge.getLiveCleanup.mockResolvedValueOnce({ status: "original", text });
    render(home(true));

    await screen.findByText(text);
    fireEvent.click(screen.getByRole("button", { name: "Copy original text" }));
    await screen.findByText("Copied");
    expect(bridge.copyText).toHaveBeenCalledExactlyOnceWith(text);
  });
});
