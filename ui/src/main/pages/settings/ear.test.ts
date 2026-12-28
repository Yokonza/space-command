import { describe, expect, it } from "vitest";
import { ear, earFor, hears } from "./ear";

describe("the hearing model and the chosen language (r36p)", () => {
  it("knows which model hears which language and names the right one to get", () => {
    expect(hears("moonshine-tiny-int8", "bn")).toBe(false);
    expect(hears("moonshine-tiny-int8", "en")).toBe(true);
    expect(hears("parakeet-tdt-0.6b-v3-int8", "de")).toBe(true);
    expect(hears("parakeet-tdt-0.6b-v3-int8", "hi")).toBe(false);
    expect(hears("openai-voice", "bn")).toBe(true);
    expect(hears("moonshine-tiny-int8", "auto")).toBe(true);
    expect(earFor("bn")?.id).toBe("whisper-large-v3-turbo-q5_0");
    expect(earFor("hi")?.id).toBe("whisper-large-v3-turbo-q5_0");
    expect(earFor("ja")?.id).toBe("sensevoice-small-int8");
    expect(earFor("fr")?.id).toBe("parakeet-tdt-0.6b-v3-int8");
  });
  it("with no model chosen it is the first on this PC, as the app picks it", () => {
    const downloads = { "parakeet-tdt-0.6b-v3-int8": { status: "ready" } } as never;
    expect(ear({ roles: { hear: null } as never, downloads })).toBe("parakeet-tdt-0.6b-v3-int8");
    expect(ear({ roles: { hear: "deepgram" } as never, downloads })).toBe("deepgram");
  });
});
