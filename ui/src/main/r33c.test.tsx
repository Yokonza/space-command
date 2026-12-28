import { describe, expect, it } from "vitest";
import { voiceFor } from "./pages/first-run/Voice";
import { ONE_KEYS, talkHelp } from "../shared/ui";
import { defaults } from "../shared/api";

describe("r33c: talk to it freely", () => {
  it("hears with Parakeet over 8 GB and the tiny model on a light PC", () => {
    expect(voiceFor(false)[0]).toBe("parakeet-tdt-0.6b-v3-int8");
    expect(voiceFor(true)[0]).toBe("moonshine-base-v2");
  });
  it("taps Right Ctrl, talks freely and answers aloud by default", () => {
    expect(defaults.keys.talk).toBe("rightctrl");
    expect(ONE_KEYS[defaults.keys.talk]).toBe("Right Ctrl");
    expect(defaults.voice.mode).toBe("hands_free");
    expect(defaults.voice.speak_replies).toBe(true);
    expect(talkHelp("hands_free")).toContain("Two quick taps quit");
  });
});
