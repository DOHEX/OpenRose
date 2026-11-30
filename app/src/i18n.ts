import { Storage } from "nsh";
import { setLocale, t } from "nsh/i18n";

/** The languages the app is translated into; Chinese is the default. */
export const languages = ["zh-CN", "en"] as const;
export type Language = (typeof languages)[number];

const KEY = "language";

/** Shows the app in the language the user picked last, Chinese on first run. */
export async function initLanguage() {
  const saved = await Storage.getItem(KEY);
  setLocale(saved === "en" ? "en" : "zh-CN");
}

/** Switches the language and remembers it. */
export function chooseLanguage(language: Language) {
  setLocale(language);
  void Storage.setItem(KEY, language);
}

/** The text of `prefix.name`; RoseLink names the translation lacks (a new model's option) show as they are. */
export function named(prefix: string, name: string): string {
  const key = `${prefix}.${name}`;
  const text = t(key);
  return text.endsWith(key) ? name : text;
}
