// r36m: every sentence of the ui is in en.json, and every table has every line with the same placeholders and room.
// @ts-expect-error: a plain JS tool without types
import { codes, english, fault, files, scan, sentences, unsaid } from "../../../checks/lang.mjs";
import en from "./en.json";
import { replied, said, use } from "./index";

const tables = import.meta.glob<Record<string, string>>(["./*.json", "!./en.json"], { eager: true, import: "default" });

test("every sentence of the ui goes through t() and is in en.json", async () => {
  expect(files().flatMap((f: string) => scan(f).bare.map((b: { key: string }) => `${f}: ${b.key}`))).toEqual([]);
  expect(Object.keys(await english())).toEqual(Object.keys(en));
});

test("every note the app writes in Rust is in said.ts", async () => {
  expect(await unsaid()).toEqual([]);
});

test("no table lacks a line or has a wrong one", async () => {
  const { formsOf } = await sentences(), bad: string[] = [];
  for (const c of codes()) {
    const t = tables[`./${c}.json`];
    for (const [k, where] of Object.entries(en as Record<string, string>)) {
      const f = fault(c, k, t[k], where, formsOf);
      if (f) bad.push(`${c}\t${k}\t${f}`);
    }
  }
  expect(bad).toEqual([]);
});

test("a sentence of the app takes its closest shape", () => {
  use("bn", { "Sent to {name}: text and a picture, {size}": "WRONG {name}", "Sent to the seeing AI ({name}): text and a picture, {size}": "RIGHT {name} {size}" });
  expect(said("Sent to the seeing AI (gpt-4o): text and a picture, 84 KB")).toBe("RIGHT gpt-4o 84 KB");
  use("en", {});
});

test("a reason says what to do, and no service's own words reach the person", () => {
  expect(said("Codex is not signed in yet.")).toBe("Codex is not signed in yet. Sign in, then try again.");
  expect(said("It gave an empty answer.")).toBe("It gave an empty answer. Try again, or choose another model.");
  use("ja", { "{name} has no model yet.": "{name} にはモデルがありません。", "Get one, then try again.": "入手してください。" });
  expect(said("Ollama has no model yet.")).toBe("Ollama にはモデルがありません。入手してください。");
  use("en", {});
  for (const [raw, kind] of [
    ["Token expired", /key does not work/], ["MCP server answered 401 Unauthorized", /key does not work/], ["MCP server github: Bad credentials", /key does not work/],
    ["The service answered with error 429.", /too many requests/], ["MCP server answered 503 Service Unavailable", /in a few minutes/], ["The service answered with error 404.", /Check the address/],
    ["MCP server notion did not start in time.", /did not start/], ["MCP server notion: -32603 internal", /did not accept/],
    ["claude gave no answer: API Error: 529 Overloaded", /in a few minutes/], ["codex gave no answer (exit code: 1): stream closed", /choose another AI/],
    ["Could not talk to codex: The pipe has been ended. (os error 109)", /choose another AI/], ["Could not make the folder D:\\x: Access is denied. (os error 5)", /disk has room/],
  ] as const) expect(said(raw), raw).toMatch(kind);
  for (const own of ["GitHub: 3 tokens left", "gpt-4o", "Your key was sent to 401 Main Street", "MCP servers"]) expect(said(own)).toBe(own);
});

test("a failed reply is told in the person's language, an answer stays as written", () => {
  const text = 'I can\'t think yet: no AI is chosen. Short commands like "scroll down" work now. Choose one in Connections, AI models.';
  use("de", tables["./de.json"]);
  expect(replied({ text, next: { line: "", button: "", action: "" } })).toMatch(/^Ich kann noch nicht denken/);
  expect(replied({ text })).toBe(text);
  use("en", {});
});
