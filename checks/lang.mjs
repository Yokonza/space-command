// Keeps the languages of the ui whole (ui/src/lang). Reads the sources as a syntax tree; draws and starts nothing.
//   node checks/lang.mjs wrap            puts t("...") around every sentence that has none (only sentences inside a
//                                        function; the ones in lists at the top of a file get t() where they are shown)
//   node checks/lang.mjs missing [code]  brings en.json up to date, then prints the lines still to translate, as
//                                        "number <tab> English <tab> where it stands", for the tables that lack them
//   node checks/lang.mjs add <code> <file>   puts "number <tab> translation" lines into that language's table
// en.json is the list of sentences with a note for the translator; it is not shipped. Numbers are places in en.json.
import { readFileSync, writeFileSync, readdirSync, existsSync } from "node:fs";
import { join, dirname, relative } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { parseSync } from "../ui/node_modules/rolldown/dist/utils-index.mjs";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), ".."), SRC = join(ROOT, "ui/src"), LANG = join(SRC, "lang");
const SKIP = /\.test\.tsx?$|test-setup|[\\/](lang|catalog)[\\/]|shared[\\/](api|say|fonts|icons)\.tsx?$|overlay[\\/](lab|body3d|glow|character|acting)\.ts$/;

const ATTRS = new Set(["aria-label", "aria-valuetext", "title", "placeholder", "alt", "label", "help", "note", "text", "detail", "hint", "line"]);
const PROPS = new Set(["label", "help", "note", "title", "text", "hint", "line", "t", "d", "detail"]);
const CALLS = new Set(["toast", "later", "ask", "say", "setNote", "setMsg", "setSaid", "push"]);
const NOT_IN = new Set(["invoke", "emit", "listen"]); // what goes to the app stays as it is
const NAMES = new Set(["Space Command", "OpenAI", "Gemini", "sha256", "C:\\Users\\you\\Notes"]);
const words = (s) => /\p{L}{2}/u.test(s) && !NAMES.has(s.trim());

export const files = (dir = SRC) => readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? files(join(dir, e.name)) : /\.tsx?$/.test(e.name) && !SKIP.test(join(dir, e.name)) ? [join(dir, e.name)] : []));
const isFn = (n) => /Function/.test(n.type);
const jsxName = (n) => n?.openingElement?.name?.name ?? "";

/** The strings an expression can turn out to be. */
function* leaves(n) {
  if (!n) return;
  if ((n.type === "Literal" && typeof n.value === "string") || n.type === "TemplateLiteral") yield n;
  else if (n.type === "ConditionalExpression") yield* leaves(n.consequent), yield* leaves(n.alternate);
  else if (n.type === "LogicalExpression") (n.operator === "&&" || (yield* leaves(n.left))), yield* leaves(n.right);
  else if (n.type === "ParenthesizedExpression" || /^TS(As|NonNull|Satisfies)/.test(n.type)) yield* leaves(n.expression);
  else if (n.type === "ArrayExpression") for (const e of n.elements) yield* leaves(e);
  else if (n.type === "MemberExpression" && n.computed && n.object.type === "ObjectExpression") for (const p of n.object.properties) yield* leaves(p.value);
  else if (n.type === "CallExpression" && n.callee.type === "MemberExpression" && /^(join|filter)$/.test(n.callee.property.name)) yield* leaves(n.callee.object);
}

/** What one file shows: `keys` (sentences in t(), or in a list at the top of the file) and `bare` (sentences without t()). */
export function scan(file, src = readFileSync(file, "utf8")) {
  const { program, errors } = parseSync(file, src);
  if (errors.length) throw new Error(`${file}: ${errors[0].message}`);
  const keys = [], bare = [], lineOf = (p) => src.slice(0, p).split("\n").length;
  let name = null, shadowed = false; // what this file calls t
  for (const s of program.body) if (s.type === "ImportDeclaration" && /\/lang$/.test(s.source.value)) for (const p of s.specifiers) if (p.imported?.name === "t") name = p.local.name;

  const kindOf = (up, attr) => {
    if (attr === "placeholder") return "hint in a box";
    if (/^aria|^title$|^alt$/.test(attr ?? "") && !/Sheet|Group|Empty|Row/.test(jsxName(up.findLast((n) => n.type === "JSXElement")))) return "read aloud";
    const at = up.findLastIndex((n) => n.type === "JSXElement" && !/^(span|strong|em|Swap|Fragment)$/.test(jsxName(n)) && jsxName(n)), el = up[at], tag = jsxName(el) || (el ? "motion" : "");
    if (el && up.slice(at).some(isFn)) return "text"; // a note after a click, not the button's own words
    if (attr === "label" && tag === "Segmented") return up.some((n) => n.type === "ObjectExpression") ? "button in a row" : "read aloud";
    if (attr === "label" && tag === "Select") return up.some((n) => n.type === "ObjectExpression") ? "choice in a list" : "read aloud";
    return { Button: "button", button: "button", MenuItem: "menu line", Pill: "small label", h1: "heading", h2: "heading", h3: "heading" }[tag] ?? "text";
  };
  const text = (n, up, attr) => {
    const full = n.type === "Literal" ? n.value : n.quasis.map((q) => q.value.cooked).join("{}");
    if (!words(full.replace(/\{\}/g, ""))) return;
    const at = { file, line: lineOf(n.start), kind: kindOf(up, attr) };
    if (up.some(isFn)) bare.push({ ...at, key: full, node: n });
    else if (n.type === "Literal") keys.push({ ...at, key: n.value });
  };
  // A list or function whose first line says "shown through t()": its strings, or what it returns.
  const marked = (n) => {
    if (!/^(Variable|Function)Declaration$/.test(n.type) || !/\/\/ shown through t\(\)/.test(src.slice(n.start).split("\n", 1)[0])) return;
    const take = (x) => {
      for (const l of leaves(x)) if (l.type === "Literal" && words(l.value)) keys.push({ key: l.value, file, line: lineOf(l.start), kind: "text" });
      if (x?.type === "ObjectExpression") x.properties.forEach((p) => take(p.value));
      if (x?.type === "ArrayExpression") x.elements.filter((e) => /Object|Array/.test(e.type)).forEach(take);
      if (x?.type === "CallExpression") take(x.callee.object);
    };
    if (n.type === "VariableDeclaration") n.declarations.forEach((d) => take(d.init));
    else (function returns(b) { for (const k in b) if (b[k] && typeof b[k] === "object") (Array.isArray(b[k]) ? b[k] : [b[k]]).forEach((c) => (c?.type === "ReturnStatement" ? take(c.argument) : c && returns(c))); })(n.body);
  };
  const visit = (n, up) => {
    if (!n || typeof n.type !== "string") return;
    const here = [...up, n];
    marked(n);
    if ((n.type === "VariableDeclarator" && n.id.name === "t") || (isFn(n) && n.params.some((p) => p.name === "t" || (p.type === "AssignmentPattern" && p.left.name === "t")))) shadowed = true;
    if (n.type === "CallExpression" && n.callee.type === "Identifier" && name && n.callee.name === name) {
      for (const l of leaves(n.arguments[0])) if (l.type === "Literal" && /\p{L}/u.test(String(l.value).replace(/\{\w+\}/g, ""))) keys.push({ key: l.value, file, line: lineOf(l.start), kind: kindOf(up, up.findLast((x) => x.type === "JSXAttribute" || x.type === "Property")?.[up.findLast((x) => x.type === "JSXAttribute" || x.type === "Property")?.type === "Property" ? "key" : "name"]?.name) });
      n.arguments.slice(1).forEach((a) => visit(a, here));
      return;
    }
    if (n.type === "CallExpression" && NOT_IN.has(n.callee.name ?? n.callee.property?.name)) {
      // its own arguments are the app's; what we do when it answers (a function in it, the then around it) is ours
      n.arguments.filter(isFn).forEach((a) => visit(a, here));
      return;
    }
    if (n.type === "CallExpression" && CALLS.has(n.callee.name)) for (const a of n.callee.name === "ask" ? n.arguments : n.arguments.slice(0, 1)) for (const l of leaves(a)) text(l, here);
    if (n.type === "JSXAttribute" && ATTRS.has(n.name.name)) for (const l of leaves(n.value?.type === "JSXExpressionContainer" ? n.value.expression : n.value)) text(l, here, n.name.name);
    if (n.type === "Property" && PROPS.has(n.key.name)) for (const l of leaves(n.value.type === "AssignmentPattern" ? n.value.right : n.value)) text(l, here, n.key.name);
    if (n.type === "JSXElement" || n.type === "JSXFragment") {
      let run = [];
      const end = () => {
        const said = run.filter((c) => c.type === "JSXText" && words(c.value));
        if (said.length) bare.push({ file, line: lineOf(said[0].start), kind: kindOf(here), run, key: run.map((c) => (c.type === "JSXText" ? c.value.replace(/\s*\n\s*/g, " ") : "{}")).join("").trim() });
        else for (const c of run) if (c.type !== "JSXText") for (const l of leaves(c.expression)) text(l, here);
        run = [];
      };
      const simple = (e) => !["ConditionalExpression", "LogicalExpression", "JSXElement", "JSXEmptyExpression", "ArrowFunctionExpression"].includes(e.type) && !(e.type === "Literal") && !(e.type === "CallExpression" && (e.callee.name === name || e.callee.property?.name === "map"));
      for (const c of n.children) {
        if (c.type === "JSXText" || (c.type === "JSXExpressionContainer" && simple(c.expression))) run.push(c);
        else {
          end();
          if (c.type === "JSXExpressionContainer") for (const l of leaves(c.expression)) text(l, here);
        }
      }
      end();
    }
    for (const k in n) if (k !== "type" && n[k] && typeof n[k] === "object") (Array.isArray(n[k]) ? n[k] : [n[k]]).forEach((c) => visit(c, here));
  };
  program.body.forEach((s) => visit(s, []));
  return { keys, bare, src, name: name ?? (shadowed ? "tr" : "t"), program };
}

/* wrap ------------------------------------------------------------------------ */

const quote = (s) => (s.includes('"') && !s.includes("'") ? `'${s.replace(/\\/g, "\\\\").replace(/\n/g, "\\n")}'` : JSON.stringify(s));
/** `t("Step {step} of {steps}", { step: task.step, steps: task.steps })` out of texts and expressions in turn. */
function call(name, parts, src, used) {
  const vars = [];
  let s = "";
  for (const p of parts) {
    if (typeof p === "string") s += p;
    else {
      let e = src.slice(p.start, p.end), key;
      const fixed = p.type === "CallExpression" && p.callee.property?.name === "toFixed" && src.slice(p.callee.object.start, p.callee.object.end).replace(/^\((.*)\)$/, "$1");
      if (fixed) {
        const money = s.endsWith("$"), fn = money ? "usd" : "num", d = p.arguments[0]?.value ?? 0;
        if (money) s = s.slice(0, -1);
        e = `${fn}(${fixed}${money && d === 2 ? "" : `, ${d}`})`;
        used.add(fn);
        key = money ? "money" : "n";
      } else {
        const last = p.type === "MemberExpression" && !p.computed ? p.property.name : p.type === "Identifier" ? p.name : "";
        key = /^\w+ \+ 1$/.test(e) ? "n" : last.length > 1 ? last : "name";
      }
      while (vars.some(([k, x]) => k === key && x !== e)) key += "2";
      if (!vars.some(([k]) => k === key)) vars.push([key, e]);
      s += `{${key}}`;
    }
  }
  return `${name}(${quote(s)}${vars.length ? `, { ${vars.map(([k, e]) => (k === e ? k : `${k}: ${e}`)).join(", ")} }` : ""})`;
}
const entities = (s) => s.replace(/&(amp|lt|gt|quot|apos|nbsp);/g, (_, e) => ({ amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: "\u00a0" })[e]);

export function wrap(file) {
  const { bare, src, name, program } = scan(file);
  const edits = [], used = new Set(["t"]);
  for (const b of bare) {
    if (b.node) {
      const n = b.node, parts = n.type === "Literal" ? [n.value] : n.quasis.flatMap((q, i) => [q.value.cooked, ...(n.expressions[i] ? [n.expressions[i]] : [])]);
      const inAttr = src[n.start - 1] === "=" ? (s) => `{${s}}` : (s) => s;
      edits.push([n.start, n.end, inAttr(call(name, parts, src, used))]);
    } else {
      // The spaces at both ends stay outside: they belong to the page, not to the sentence.
      const first = b.run[0], last = b.run.at(-1);
      const texts = b.run.map((c, i) => {
        if (c.type !== "JSXText") return c.expression;
        let v = c.value.replace(/[ \t]*\n\s*/g, "\n").replace(/^\n+/, i ? " " : "").replace(/\n+$/, i < b.run.length - 1 ? "" : "").replace(/\n/g, " ");
        return entities(v);
      });
      const lead = first.type === "JSXText" ? first.value.match(/^\s*/)[0].length : 0, tail = last.type === "JSXText" ? last.value.match(/\s*$/)[0].length : 0;
      if (typeof texts[0] === "string") texts[0] = texts[0].trimStart();
      if (typeof texts.at(-1) === "string") texts.push(texts.pop().trimEnd());
      edits.push([first.start + lead, last.end - tail, `{${call(name, texts, src, used)}}`]);
    }
  }
  if (!edits.length) return 0;
  let out = src;
  for (const [a, z, s] of edits.sort((x, y) => y[0] - x[0])) out = out.slice(0, a) + s + out.slice(z);
  const had = program.body.find((s) => s.type === "ImportDeclaration" && /\/lang$/.test(s.source.value));
  if (!had) {
    const at = program.body.filter((s) => s.type === "ImportDeclaration").at(-1)?.end ?? 0;
    let from = relative(dirname(file), LANG).replace(/\\/g, "/");
    if (!from.startsWith(".")) from = "./" + from;
    const what = [...used].map((u) => (u === "t" && name !== "t" ? `t as ${name}` : u)).join(", ");
    out = out.slice(0, at) + `${at ? "\n" : ""}import { ${what} } from "${from}";${at ? "" : "\n"}` + out.slice(at);
  }
  writeFileSync(file, out);
  return edits.length;
}

/* The list of sentences and the tables ------------------------------------------ */

const read = (code) => (existsSync(join(LANG, `${code}.json`)) ? JSON.parse(readFileSync(join(LANG, `${code}.json`), "utf8")) : {});
const write = (code, table) => writeFileSync(join(LANG, `${code}.json`), JSON.stringify(table, null, 1) + "\n");
export const codes = () => readdirSync(LANG).filter((f) => /\.json$/.test(f) && f !== "en.json").map((f) => f.slice(0, -5));

/** Every sentence the ui can show, with a note: what it is and on which page. */
export async function sentences() {
  const all = new Map(), put = (key, note) => all.set(key, (all.get(key) ?? new Set()).add(note));
  for (const f of files()) {
    const page = relative(SRC, f).replace(/\\/g, "/").replace(/^(main|shared)\/(pages\/|parts\/)?|\.tsx?$/g, "").replace("/", " ");
    for (const k of scan(f).keys) put(k.key, `${k.kind}, ${page}`);
  }
  const from = (p) => import(pathToFileURL(join(SRC, p)).href);
  const { connectors } = await from("catalog/connectors.ts"), { downloads } = await from("catalog/downloads.ts"), { SAID } = await from("lang/said.ts"), { formsOf, NAMED } = await from("lang/names.ts");
  for (const c of connectors) {
    if (/^(custom-|local-files|windows-voices)/.test(c.id)) put(c.name, "text, name of a service");
    for (const s of [c.summary, c.unsupported]) if (s) put(s, `text, about ${c.name}`);
    for (const a of c.abilities) put(a, "text, what a service can do");
    for (const x of c.fields) put(x.label, "text, name of a box"), put(x.help, `text, about ${c.name}`);
  }
  const en = new Intl.DisplayNames("en", { type: "language" }), named = new Set(NAMED.map((c) => en.of(c)));
  for (const d of downloads) {
    for (const s of [d.summary, d.gpu, ...d.details]) put(s, `text, about the model ${d.name}`);
    if (d.badge) put(d.badge, "small label, models");
    if (d.licence.includes(",")) put(d.licence, "text, licence of a model");
    for (const l of d.languages) if (!named.has(l)) put(l, "text, languages of a model");
  }
  for (const g of JSON.parse(readFileSync(join(ROOT, "core/src/say.json"), "utf8"))) put(g.kind, "heading, What can I say"), g.orders.forEach((o) => put(o.say, "what an English spoken order means"));
  const bar = readFileSync(join(ROOT, "ui/bar.html"), "utf8").split("<body>")[1].replace(/<script[^]*?<\/script>/g, "");
  for (const [, a, s] of bar.matchAll(/(aria-label|title|placeholder)="([^"]+)"/g)) if (words(s)) put(s, `${a === "placeholder" ? "hint in a box" : "read aloud"}, bar`);
  for (const [, s] of bar.matchAll(/>\s*([^<>]*\p{L}[^<>]*?)\s*</gu)) put(s, "button, bar");
  // Buttons written as HTML that localize() translates in place.
  for (const [, s] of readFileSync(join(SRC, "overlay/captions.ts"), "utf8").matchAll(/(?:aria-label|title)="([^"$]+)"/g)) put(s, "read aloud, button under a reply on the screen");
  for (const s of SAID) put(s, "text, written by the app");
  return { all, formsOf };
}

/** The app's own notes: what app/src hands to toast(), as text or by its const, and is not in said.ts. The ui shows
 *  notes through said(). A note made elsewhere and passed on as a variable is not seen here; replies stay as written.
 *  Also every sentence of the file that sets up an AI (`say_setup`): its steps, its reasons and its end. */
export async function unsaid(root = ROOT) {
  const { SAID } = await import(pathToFileURL(join(SRC, "lang/said.ts")).href);
  const shape = (s) => s.replace(/\{\w*(:[^}]*)?\}/g, "{}"), out = [];
  const has = (s) => SAID.some((k) => new RegExp(`^${shape(s).replace(/[.*+?^$()|[\]\\]/g, "\\$&").replace(/\{\}/g, ".*")}$`, "s").test(k)); // what a {} becomes may be written out
  const rust = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? rust(join(dir, e.name)) : /\.rs$/.test(e.name) && !/tests?\.rs$/.test(e.name) ? [join(dir, e.name)] : []));
  const text = (s) => s.replace(/\\\r?\n\s*/g, "").replace(/\\(["\\])/g, "$1"), STR = '"((?:[^"\\\\]|\\\\[^])*)"';
  for (const f of rust(join(root, "app/src"))) {
    const src = readFileSync(f, "utf8"), consts = Object.fromEntries([...src.matchAll(new RegExp(`const (\\w+): &str =\\s*${STR}`, "g"))].map((m) => [m[1], m[2]]));
    for (const m of src.matchAll(new RegExp(`\\.toast\\(\\s*(?:&format!\\(\\s*)?(?:${STR}|([A-Z_]+)\\b)`, "g"))) {
      const s = text(m[1] ?? consts[m[2]] ?? m[2]);
      if (words(s.replace(/\{[^}]*\}/g, "")) && !has(s)) out.push(`${relative(root, f)}:${src.slice(0, m.index).split("\n").length} ${s}`);
    }
    if (!src.includes("fn say_setup(")) continue;
    // "{name} {} for you now{with}." is several sentences: one of them in the list will do.
    const some = (s) => SAID.some((k) => new RegExp(`^${shape(s).split("{}").map((x) => x.replace(/[.*+?^$()|[\]\\]/g, "\\$&")).join(".*")}$`, "s").test(k));
    // Not what goes to the AI (`system`) or into the list of connections (`message`), and no comment.
    for (const m of src.split("#[cfg(test)]")[0].replace(/^\s*\/\/.*$/gm, "").matchAll(new RegExp(`(system: |message: )?${STR}`, "g"))) {
      const s = text(m[2]).replace(/^Setup could not be completed\. /, ""); // the page's own heading
      if (!m[1] && /^[A-Z{].* .*\.$/s.test(s) && !has(s) && !some(s)) out.push(`${relative(root, f)}:${src.slice(0, src.indexOf(m[2])).split("\n").length} ${s}`);
    }
  }
  return out;
}

const TIGHT = ["button in a row", "button", "small label", "menu line", "choice in a list"];
const note = (set) => {
  const l = [...set].sort((a, b) => (TIGHT.findIndex((t) => a.startsWith(t + ",")) + 1 || 9) - (TIGHT.findIndex((t) => b.startsWith(t + ",")) + 1 || 9));
  return l.slice(0, 2).join("; ");
};
/** en.json as it should be: the order stays, what is gone leaves, what is new comes last. */
export async function english() {
  const { all } = await sentences(), had = read("en"), out = {};
  for (const k of [...Object.keys(had).filter((k) => all.has(k)), ...[...all.keys()].filter((k) => !(k in had))]) out[k] = note(all.get(k));
  return out;
}

/** How wide a text is, in small Latin letters (a rough measure: enough to tell what cannot fit). */
export const width = (s) => [...s].reduce((n, c) => n + (/\p{Mn}|[\u200b-\u200f\u2060-\u2069]/u.test(c) ? 0 : /\p{Mc}/u.test(c) ? 0.5 : /[\u1100-\u11ff\u2e80-\ud7ff\uff00-\uff60]/.test(c) ? 1.85 : /[iljtfr.,:;'!| ]/.test(c) ? 0.55 : /[\p{Lu}mwMW]/u.test(c) ? 1.3 : 1), 0);
/** The most a translation may take where it stands (null: it can wrap). Measured on the narrowest screen, 1366x768. */
export function room(key, where) {
  const w = Math.max(...key.replace(/ ~ .*$/, "").split("|").map(width));
  if (where.startsWith("button in a row,")) return Math.max(13, w * 1.9);
  if (where.startsWith("button,")) return Math.max(18, w * 2);
  if (where.startsWith("small label,")) return Math.max(20, w * 2);
  if (where.startsWith("menu line,")) return 30;
  return null;
}

const holes = (s) => [...new Set(s.match(/\{\w+\}/g) ?? [])].sort().join();
/** What is wrong with one line of one table, or nothing. */
export function fault(code, key, value, where, formsOf) {
  if (typeof value !== "string" || !value.trim()) return "is missing";
  const plain = key.replace(/ ~ .*$/, ""), forms = value.split("|"), want = key.includes("|") ? formsOf(code).length : 1;
  if (forms.length !== want) return `has ${forms.length} forms, not ${want}`;
  // One and two may be words ("a step", "two steps"); every other form keeps the number.
  const need = holes(plain);
  if (forms.some((f, i) => holes(f) !== need && !(want > 1 && i < forms.length - 1 && holes(f.replace(/$/, "{n}")) === need))) return `has the placeholders ${holes(value) || "none"}, not ${need || "none"}`;
  if (/[<>&]/.test(value)) return "has a sign that is not text (< > &)";
  if ((plain.match(/\*/g) ?? []).length !== (value.match(/\*/g) ?? []).length) return "has other *stars*";
  if (/[.!?]$/.test(plain) && !/[.!?।۔。！？؟…:]["”»」』]?$/.test(value) && code !== "th") return "lost its full stop";
  const max = room(key, where);
  if (max && Math.max(...forms.map(width)) > max) return `is ${Math.ceil(Math.max(...forms.map(width)))} wide, over ${Math.floor(max)}: too long for its button`;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [cmd, ...rest] = process.argv.slice(2);
  if (cmd === "wrap") for (const f of files()) { const n = wrap(f); if (n) console.log(`${n}\t${relative(ROOT, f)}`); }
  if (cmd === "missing") {
    const table = await english(), keys = Object.keys(table), { formsOf } = await sentences();
    if (JSON.stringify(table) !== JSON.stringify(read("en"))) write("en", table);
    const bare = files().flatMap((f) => scan(f).bare);
    for (const b of bare) console.error(`not in t(): ${relative(ROOT, b.file)}:${b.line} ${b.key}`);
    if (bare.length) console.error(`${bare.length} sentences are not in t(): run "node checks/lang.mjs wrap" first.`);
    const rust = await unsaid();
    for (const r of rust) console.error(`not in said.ts: ${r}`);
    if (rust.length) process.exitCode = 1, console.error(`${rust.length} sentences of the app are not in ui/src/lang/said.ts: add them there first.`);
    const lack = new Map();
    for (const c of rest.length ? rest : codes()) { const have = read(c); keys.forEach((k, i) => { if (fault(c, k, have[k], table[k], formsOf)) lack.set(i, [...(lack.get(i) ?? []), c]); }); }
    for (const [i, cs] of [...lack].sort((a, b) => a[0] - b[0])) console.log(`${i}\t${keys[i]}\t${table[keys[i]]}${rest.length === 1 ? "" : `\t${cs.length === codes().length ? "all" : cs.join()}`}`);
    console.error(`${lack.size} of ${keys.length} lines to translate`);
  }
  if (cmd === "add") {
    const [code, file] = rest, table = read("en"), keys = Object.keys(table), have = read(code), { formsOf } = await sentences();
    let bad = 0;
    for (const l of readFileSync(file, "utf8").replace(/^\ufeff/, "").split(/\r?\n/)) {
      const m = /^(\d+)\t(.+)$/.exec(l), k = m && keys[m[1]];
      if (!l.trim()) continue;
      if (!k) { bad++; console.log(`not a line of the list: ${l}`); continue; }
      const v = m[2].trim(), f = fault(code, k, v, table[k], formsOf);
      if (f) bad++, console.log(`${m[1]}\t${k}\t${v}\t${f}`);
      have[k] = v; // kept even so: the test names it until it is right
    }
    write(code, Object.fromEntries(keys.filter((k) => k in have).map((k) => [k, have[k]])));
    console.log(`${code}: ${keys.filter((k) => k in have).length} of ${keys.length} lines, ${bad} to look at`);
  }
  if (cmd === "bare") for (const f of files()) for (const b of scan(f).bare) console.log(`${relative(ROOT, f)}:${b.line}\t${b.kind}\t${b.key}`);
}
