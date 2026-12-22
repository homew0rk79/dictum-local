// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { invoke, listen } from "./invoke";

afterEach(() => vi.unstubAllGlobals());

it("uses the caller's fallback in a browser and returns a safe event cleanup", async () => {
  const handler = vi.fn();
  expect(await invoke("read", undefined, () => ["preview"])).toEqual(["preview"]);
  (await listen("change", handler))();
  expect(handler).not.toHaveBeenCalled();
});

it("forwards desktop commands and their rejection to the caller", async () => {
  const native = vi.fn().mockResolvedValueOnce("desktop").mockRejectedValueOnce(new Error("unavailable"));
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke: native });
  expect(await invoke("read", { id: 1 }, () => "preview")).toBe("desktop");
  expect(native).toHaveBeenCalledWith("read", { id: 1 }, undefined);
  await expect(invoke("read", {}, () => "preview")).rejects.toThrow("unavailable");
});
