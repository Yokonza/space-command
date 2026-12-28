// The app in the person's language. English is the key and the fallback: t("Save"), t("{n} step|{n} steps", { n }).
// Each table (<code>.json) is a file of its own; only the chosen one is loaded. `node checks/lang.mjs` keeps them whole.
import { LANGS, NAMED, formsOf, type Lang } from "./names";
import { NEXT, RAW, SAID } from "./said";
export { LANGS, type Lang } from "./names";

type Table = Record<string, string>;
const files = import.meta.glob<{ default: Table }>(["./*.json", "!./en.json"]);

const KEY = "sc.lang"; // this PC's storage, shared by every window; empty: the language of Windows
let code: Lang = "en";
let table: Table = {};
const subs = new Set<() => void>();
export const lang = () => code;
export const onLang = (f: () => void) => (subs.add(f), () => void subs.delete(f));

/** The first language Windows names that we have. Chinese goes by script, the others by language alone. */
export function match(tags: readonly string[]): Lang {
  for (const tag of tags) {
    const base = tag.split("-")[0].toLowerCase();
    if (base === "zh") return /hant|tw|hk|mo/i.test(tag) ? "zh-Hant" : "zh-Hans";
    const hit = (Object.keys(LANGS) as Lang[]).find((l) => l.split("-")[0] === base);
    if (hit) return hit;
  }
  return "en";
}
export const ofWindows = () => match(navigator.languages ?? []);

/** The language chosen in Settings; "" follows Windows. */
export function chosen(): Lang | "" {
  try {
    const c = localStorage.getItem(KEY) ?? "";
    return c in LANGS ? (c as Lang) : "";
  } catch {
    return "";
  }
}

async function load() {
  const want = chosen() || ofWindows();
  const next = want === "en" ? {} : (await files[`./${want}.json`]()).default;
  if (want === (chosen() || ofWindows())) use(want, next); // else another choice came in meanwhile
}
/** Shows this table now, in this window. */
export function use(c: Lang, next: Table) {
  code = c;
  table = next;
  document.documentElement.lang = c;
  document.documentElement.dir = c === "ar" || c === "ur" ? "rtl" : "ltr";
  subs.forEach((f) => f());
}
/** Changes the language at once, here and in every other window. */
export function setLang(c: Lang | "") {
  if (c) localStorage.setItem(KEY, c);
  else localStorage.removeItem(KEY);
  return load();
}
addEventListener("storage", (e) => e.key === KEY && void load().catch(() => {}));
/** The first table; a window draws after it. One that cannot be read leaves English. */
export const ready = load().catch(() => {});

/* Numbers and plurals -------------------------------------------------------- */

const locale = () => (code === "ar" ? "ar-u-nu-latn" : code); // 1, 2, 3 in Arabic, as in Windows
const format = (v: number, o: Intl.NumberFormatOptions) => new Intl.NumberFormat(locale(), { useGrouping: false, ...o }).format(v);
/** 8.4 with one digit reads "8.4" here, "8,4" in German, "৮.৪" in Bangla. */
export const num = (v: number, digits?: number) => format(v, digits === undefined ? {} : { minimumFractionDigits: digits, maximumFractionDigits: digits });
export const usd = (v: number, digits = 2) => {
  const s = format(v, { style: "currency", currency: "USD", currencyDisplay: "narrowSymbol", minimumFractionDigits: digits, maximumFractionDigits: digits });
  return document.documentElement.dir === "rtl" ? `\u2066${s.replace(/[\u200e\u200f]/g, "")}\u2069` : s; // the sign stays on its side of the number
};
/** 0.6 reads "60%". */
export const pct = (v: number) => format(v, { style: "percent", maximumFractionDigits: 0 });
export const size = (mb: number) => (mb >= 1024 ? format(mb / 1024, { style: "unit", unit: "gigabyte", minimumFractionDigits: 1, maximumFractionDigits: 1 }) : format(mb, { style: "unit", unit: "megabyte" }));
/** "Polish, French and German" */
export const listed = (names: string[]) => new Intl.ListFormat(locale()).format(names);
/** Dates: the regional format of Windows when it is for this language, else this language's own. */
export const dateLocale = (region?: string) => (region?.split("-")[0].toLowerCase() === code.split("-")[0] ? region : locale());

type Vars = Record<string, string | number>;
const fill = (s: string, vars: Vars) =>
  s.replace(/\{(\w+)\}/g, (all, k: string) => {
    const v = vars[k];
    if (v === undefined) return all;
    const w = typeof v === "number" ? num(v) : v;
    return document.documentElement.dir === "rtl" ? `\u2068${w}\u2069` : w; // a name in Latin letters keeps its own order
  });

/** The sentence in the person's language; `n` picks the form when there is more than one. */
export function t(key: string, vars?: Vars): string {
  let s = table[key] ?? key.replace(/ ~ .*$/, ""); // "Ask ~ about a folder": the same English word, another meaning
  if (key.includes("|") && typeof vars?.n === "number") {
    const c = table[key] ? code : "en", forms = s.split("|");
    s = forms[formsOf(c).indexOf(new Intl.PluralRules(c).select(vars.n))] ?? forms[forms.length - 1];
  }
  return vars ? fill(s, vars) : s;
}

/** A language the catalog names in English ("German"), named in the person's language. */
export function language(name: string) {
  const en = new Intl.DisplayNames("en", { type: "language" }), c = NAMED.find((x) => en.of(x) === name);
  return code !== "en" && c ? (new Intl.DisplayNames(code, { type: "language" }).of(c) ?? name) : t(name);
}

// Sentences of the app with a name or number in them, each as the shape to look for.
// The one with the most words first: "Sent to the seeing AI ({name})" is not "Sent to {name}".
const shapes = SAID.filter((s) => s.includes("{")).sort((a, b) => b.replace(/\{\w+\}/g, "").length - a.replace(/\{\w+\}/g, "").length).map((s) => [s, new RegExp(`^${s.replace(/[.*+?^$()|[\]\\]/g, "\\$&").replace(/\{(\w+)\}/g, "(?<$1>.+?)")}$`, "s")] as const);
/** A sentence the app wrote, in the person's language; a bare reason gets what to do about it. One that is not in the
 *  list stays as it is. */
export function said(text: string): string {
  if (!text) return text;
  text = RAW.find(([re]) => re.test(text))?.[1] ?? text;
  const next = (s: string) => (NEXT[s] ? (/^(ja|zh)/.test(code) ? "" : " ") + t(NEXT[s]) : "");
  if (table[text] || NEXT[text]) return t(text) + next(text);
  for (const [s, re] of shapes) {
    const m = (code !== "en" || NEXT[s]) && re.exec(text);
    if (m) return t(s, m.groups) + next(s);
  }
  return text;
}

/** The words of a reply. A failure is told in the app's own words, so said() may know them; an answer stays as it was written. */
export const replied = (r: { text: string; next?: unknown }) => (r.next ? said(r.text) : r.text);

/** Translates a page written in HTML (the bar, the caption's buttons) now, and again each time the returned function runs. */
export function localize(root: HTMLElement) {
  const all: [string, (s: string) => void][] = [];
  const texts = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n; (n = texts.nextNode() as Text | null); ) if (n.data.trim() && n.parentElement?.localName !== "script") { const node = n; all.push([n.data.trim(), (s) => (node.data = s)]); }
  for (const e of root.querySelectorAll("*")) for (const a of ["aria-label", "title", "placeholder"]) if (e.hasAttribute(a)) all.push([e.getAttribute(a)!, (s) => e.setAttribute(a, s)]);
  const apply = () => all.forEach(([en, put]) => put(t(en)));
  apply();
  return apply;
}
