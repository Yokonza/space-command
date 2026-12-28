import { defineConfig } from "vitest/config";
// @ts-expect-error: the ui has no node types; only this file reads the disk
import { readFileSync } from "node:fs";
import react from "@vitejs/plugin-react";

// In the shipped app a language is only its sentences, in the order of en.json; the English keys are there once.
const dir = new URL("./src/lang/", import.meta.url), read = (f: string): Record<string, string> => JSON.parse(readFileSync(new URL(f, dir), "utf8"));
const tables = {
  name: "lang-tables",
  apply: "build" as const,
  enforce: "post" as const,
  resolveId: (id: string) => (id === "virtual:lang-keys" ? "\0lang-keys" : undefined),
  load: (id: string) => (id === "\0lang-keys" ? `export default ${JSON.stringify(Object.keys(read("en.json")))}` : undefined),
  transform(_: string, id: string) {
    const f = /\/src\/lang\/([\w-]+\.json)$/.exec(id)?.[1];
    if (!f || f === "en.json") return;
    const have = read(f), said = Object.keys(read("en.json")).map((k) => have[k] ?? 0); // 0: not there, English shows
    return { code: `import keys from "virtual:lang-keys";const said=${JSON.stringify(said)};export default Object.fromEntries(keys.map((k,i)=>[k,said[i]]).filter((x)=>x[1]))`, map: null };
  },
};

// Every font comes as .woff2; its old .woff copy is for browsers from before 2016.
const oldFonts = {
  name: "old-fonts",
  apply: "build" as const,
  generateBundle(_: unknown, bundle: Record<string, { type: string; source?: string | Uint8Array }>) {
    for (const [f, a] of Object.entries(bundle)) {
      if (f.endsWith(".woff")) delete bundle[f];
      else if (f.endsWith(".css")) a.source = String(a.source).replace(/,\s*url\([^)]*\.woff\)\s*format\(["']?woff["']?\)/g, "");
    }
  },
};

export default defineConfig({
  plugins: [react(), tables, oldFonts],
  clearScreen: false,
  server: { port: 5173, strictPort: false, fs: { allow: [".."] } },
  build: { rollupOptions: { input: { main: "index.html", overlay: "overlay.html", bar: "bar.html" } } }, // character-lab.html is ours: only on the dev server
  // The clock of a whole test only ends one that hangs: a busy PC makes a test ten times slower. A wait for something
  // that never comes fails after 15 s (test-setup.ts).
  test: { environment: "jsdom", globals: true, testTimeout: 120_000, setupFiles: ["./src/test-setup.ts"] },
});
