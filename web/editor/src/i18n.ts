import { en } from "./i18n/en.ts";
export type Lang = "fr" | "en";
let lang: Lang = "fr";
try {
  const s = localStorage.getItem("poptune-lang");
  lang = s === "fr" || s === "en" ? s : navigator.language.startsWith("fr") ? "fr" : "en";
} catch {
  /* no storage: French */
}
export const language = () => lang;
export function setLanguage(l: Lang) {
  lang = l;
  document.documentElement.lang = l;
  try {
    localStorage.setItem("poptune-lang", l);
  } catch {
    /* not kept */
  }
}
/** The French text is the key; `{0}`, `{1}` are replaced. */
export function tr(fr: string, ...v: (string | number)[]) {
  const s = lang === "en" ? (en[fr] ?? fr) : fr;
  return v.reduce<string>((t, x, i) => t.replace(`{${i}}`, String(x)), s);
}
