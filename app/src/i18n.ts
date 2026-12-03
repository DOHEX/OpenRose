import { Storage } from "nsh";
import { setLocale, t, type TranslationKey } from "nsh/i18n";
import { Rose } from "./rose/native";

/** The languages the app is translated into; Chinese is the default. */
export const languages = ["zh-CN", "en"] as const;
export type Language = (typeof languages)[number];

const KEY = "language";
let revision = 0;

/** Shows the app, and what the platform shows for it (Android: the notifications), in `language`. */
function apply(language: Language) {
  setLocale(language);
  Rose.setLanguage(language);
}

/** Shows the app in the language the user picked last, Chinese on first run. */
export function initLanguage() {
  const rev = revision;
  setLocale("zh-CN");
  void Storage.getItem(KEY)
    .then((saved) => {
      if (revision !== rev) return;
      apply(saved === "en" ? "en" : "zh-CN");
    })
    .catch(() => {
      if (revision !== rev) return;
      apply("zh-CN");
    });
}

/** Switches the language and remembers it. */
export function chooseLanguage(language: Language) {
  revision += 1;
  apply(language);
  void Storage.setItem(KEY, language).catch(() => {});
}

/** The text of `prefix.name`; RoseLink names the translation lacks (a new model's option) show as they are. */
export function named(prefix: string, name: string): string {
  const key = `${prefix}.${name}`;
  const text = t(key as TranslationKey);
  return text.endsWith(key) ? name : text;
}
