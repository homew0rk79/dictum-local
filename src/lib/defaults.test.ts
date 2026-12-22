import { describe, expect, it } from "vitest";
import { defaultSettings } from "./defaults";

describe("privacy-preserving defaults", () => {
  it("never stores audio", () => {
    expect(defaultSettings.history.storeAudio).toBe(false);
  });

  it("defaults to the local batch and Live models", () => {
    expect(defaultSettings.model).toBe("whisper-base");
    expect(defaultSettings.realtime.model).toBe("nemotron-streaming");
  });

});
