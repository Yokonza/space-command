import { describe, expect, it } from "vitest";
import { contrast, fitAccent } from "./store";

describe("accent colour", () => {
  it("reads at 4.5:1 or better on every theme, with readable text on it", () => {
    for (const c of ["#5751DC", "#2F6FEB", "#0E9F8C", "#D9480F", "#C2255C", "#171923"])
      for (const [theme, bg] of [["light", "#f3f4f8"], ["dark", "#12141b"], ["purple", "#17122b"]] as const) {
        const f = fitAccent(c, theme);
        expect(contrast(f.accent, bg), `${c} on ${theme}`).toBeGreaterThanOrEqual(4.5);
        expect(contrast(f.accent, f.ink), `text on ${c} in ${theme}`).toBeGreaterThanOrEqual(4.5);
      }
  });
});
