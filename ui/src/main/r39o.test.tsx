import { render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { invoke } from "../shared/api";
import { AppProvider } from "../shared/store";
import { ChooseAI, localBrain, tooHeavy } from "./pages/first-run/ChooseAI";
import { isSlow, voiceFor, VoiceStep } from "./pages/first-run/Voice";

describe("r39o: a weak PC", () => {
  it("gets the small ear and Windows' own voice with four threads or fewer, whatever its memory", () => {
    expect([isSlow(4), isSlow(2), isSlow(8), isSlow(0), isSlow()]).toEqual([true, true, false, false, false]);
    expect(voiceFor(false, true)).toEqual(["moonshine-tiny-int8"]);
    expect(voiceFor(true, true)).toEqual(["moonshine-tiny-int8"]);
    expect(voiceFor(true)).toEqual(["moonshine-base-v2", "piper-kristin-medium"]);
    expect(voiceFor(false)).toEqual(["parakeet-tdt-0.6b-v3-int8", "piper-kristin-medium"]);
  });
  it("takes Windows' voice by itself, with no download", async () => {
    render(<AppProvider><VoiceStep slow /></AppProvider>);
    await waitFor(async () => expect((await invoke("state")).roles.speak).toMatch(/^windows-voices/));
  });
  it("is weak with little memory and no graphics card that can carry the AI", () => {
    expect([tooHeavy(true, 0), tooHeavy(true, 2048), tooHeavy(true, 8192), tooHeavy(false, 0)]).toEqual([true, true, false, false]);
  });
  it("says a local AI is too heavy and what to use instead, only there", async () => {
    const show = (heavy: boolean) => render(<AppProvider><ChooseAI local={localBrain(4096)} light heavy={heavy} /></AppProvider>);
    const a = show(true);
    expect(await screen.findByText(/too heavy for this PC.*work without any AI.*an account of yours/)).toBeTruthy();
    expect(screen.queryByText("Best for this PC")).toBeNull();
    a.unmount();
    show(false);
    expect(await screen.findByText("Best for this PC")).toBeTruthy();
    expect(screen.queryByText(/too heavy/)).toBeNull();
  });
});
