import { computed, effect, locale, localeSettings, signal, Storage } from "nsh";
import { setLocale, t, type TranslationKey } from "nsh/i18n";
import { Rose } from "./rose/native";

/** The languages the app is translated into, as `locales/` tags them. */
export const languages = ["zh", "en"] as const;
export type Language = (typeof languages)[number];

/** What the user can pick: the system's language, or one of the app's. */
export const languageChoices = ["system", ...languages] as const;
export type LanguageChoice = (typeof languageChoices)[number];

const KEY = "language";
let revision = 0;
let following = false;

/** The language the user picked; the system's by default. */
export const languageChoice = signal<LanguageChoice>("system");

/**
 * The language `t` shows while the app follows the system: the first of the system's preferred languages the app
 * has (`zh-Hans-CN` and `zh-TW` reach `zh`), else the system locale's, else English. Only while `setLocale(null)`: a
 * set locale goes first in `localeSettings().languages` and is `locale()`.
 */
function systemLanguage(): Language {
  for (const tag of [...localeSettings().languages, locale()]) {
    const base = tag.toLowerCase().split(/[-_]/)[0];
    const found = languages.find((l) => l === base);
    if (found) return found;
  }
  return "en";
}

/** The language the app shows. */
const shown = computed<Language>(() => {
  const choice = languageChoice();
  return choice === "system" ? systemLanguage() : choice;
});

/** Shows the app in `choice`: a language whatever the system's, or the system's again. */
function show(choice: LanguageChoice) {
  setLocale(choice === "system" ? null : choice);
  languageChoice.set(choice);
}

/** From now on, has Rose show what the platform shows outside the app (Android: the notifications) in the app's language. */
function follow() {
  if (following) return;
  following = true;
  effect(() => Rose.setLanguage(shown()));
}

/** Shows the app in the language the user picked last, the system's until they pick one. */
export function initLanguage() {
  const rev = revision;
  setLocale(null);
  void Storage.getItem(KEY)
    .then((saved) => {
      if (revision !== rev) return;
      show(languageChoices.find((c) => c === saved) ?? "system");
      follow();
    })
    .catch(() => {
      if (revision !== rev) return;
      follow();
    });
}

/** Switches the language, or back to the system's, and remembers it. */
export function chooseLanguage(choice: LanguageChoice) {
  revision += 1;
  show(choice);
  follow();
  void Storage.setItem(KEY, choice).catch(() => {});
}

/** The text of `prefix.name`; RoseLink names the translation lacks (a new model's option) show as they are. */
export function named(prefix: string, name: string): string {
  const key = `${prefix}.${name}`;
  const text = t(key as TranslationKey);
  return text.endsWith(key) ? name : text;
}
