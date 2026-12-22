import { describe, expect, it } from "vitest";
import { defaultSettings } from "./defaults";

describe("privacy-preserving defaults", () => {
  it("never stores audio and requests zero retention", () => {
    expect(defaultSettings.history.storeAudio).toBe(false);
    expect(defaultSettings.zeroRetention).toBe(true);
  });

  it("defaults to local transcription without a hosted formatter", () => {
    expect(defaultSettings.provider).toBe("offline");
    expect(defaultSettings.model).toBe("whisper-base");
    expect(defaultSettings.formatting.enabled).toBe(false);
  });

});
