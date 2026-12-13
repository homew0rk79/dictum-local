import { describe, expect, it } from "vitest";
import { browserBootstrap, defaultSettings } from "./defaults";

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

  it("ships interchangeable providers", () => {
    expect(browserBootstrap.providers.map((provider) => provider.id)).toEqual(expect.arrayContaining(["openrouter", "mistral", "local", "offline", "openai", "groq", "deepgram", "elevenlabs", "assemblyai", "soniox"]));
  });
});
