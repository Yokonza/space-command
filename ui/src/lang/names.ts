// The languages of the ui and how each counts. No imports: checks/lang.mjs reads this file too.
/** Every language by its own name, as the person looks for it. */
export const LANGS = {
  en: "English", bn: "বাংলা", hi: "हिन्दी", ur: "اردو", ar: "العربية", es: "Español", "pt-BR": "Português (Brasil)", fr: "Français", de: "Deutsch", it: "Italiano",
  tr: "Türkçe", ru: "Русский", uk: "Українська", pl: "Polski", id: "Bahasa Indonesia", vi: "Tiếng Việt", th: "ไทย", ja: "日本語", ko: "한국어", "zh-Hans": "简体中文", "zh-Hant": "繁體中文",
};
export type Lang = keyof typeof LANGS;

const SLAVIC = ["one", "few", "many"], ONE = ["other"];
/** The forms a counted sentence has, in the order the tables write them, with "|" between. */
export const FORMS: Partial<Record<Lang, string[]>> = { ru: SLAVIC, uk: SLAVIC, pl: SLAVIC, ar: ["zero", "one", "two", "few", "many", "other"], id: ONE, vi: ONE, th: ONE, ja: ONE, ko: ONE, "zh-Hans": ONE, "zh-Hant": ONE };
export const formsOf = (c: Lang) => FORMS[c] ?? ["one", "other"];

/** The languages the catalog names in English. */
export const NAMED = "en bg hr cs da nl et fi fr de el hu it lv lt mt pl pt ro sk sl es sv ru uk zh ja ko yue cmn en-US en-GB pt-BR hi bn ar".split(" ");
