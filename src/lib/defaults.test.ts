import { describe, expect, it } from "vitest";
import { defaultSettings } from "./defaults";

describe("privacy-preserving defaults", () => {
  it("omits retired settings from the browser bootstrap defaults", () => {
    for (const setting of ["history", "snippetsVerbatim", "sync"]) {
      expect(defaultSettings).not.toHaveProperty(setting);
    }
  });

  it("defaults to the local batch and Live models", () => {
    expect(defaultSettings.model).toBe("whisper-base");
    expect(defaultSettings.realtime.model).toBe("nemotron-streaming");
  });

});
