import i18next from "i18next";
import en from "./en.json";

/** The languages of the interface, by their own names. */
export const LANGUAGES = {
  en: "English",
  de: "Deutsch",
  es: "Español",
  fr: "Français",
  it: "Italiano",
  nl: "Nederlands",
  pl: "Polski",
  pt: "Português",
  ru: "Русский",
  zh: "简体中文",
  ja: "日本語",
} as const;

export type Language = keyof typeof LANGUAGES;

type Words = { interface: Record<string, string>; server: Record<string, string> };

const KEPT = "language";
const PLUGINS = "plugins";
const files = import.meta.glob<Words>(["./*.json", "!./en.json"], { import: "default" });

const isKnown = (tag: string | null | undefined): tag is Language => !!tag && Object.hasOwn(LANGUAGES, tag);

void i18next.init({
  lng: "en",
  fallbackLng: "en",
  resources: { en },
  ns: ["interface", "server"],
  defaultNS: "interface",
  keySeparator: false,
  nsSeparator: false,
  contextSeparator: "|",
  interpolation: { escapeValue: false },
});

/** The words of the interface. The English text is the key, so a missing one is still readable. */
export const t = (words: string, values: Record<string, string | number> = {}): string => i18next.t(words, values);

/** Marks words that are kept in a constant and translated when they are drawn. */
export const word = (words: string) => words;

export const language = () => i18next.language as Language;

/** The language for numbers and dates, with the region of the browser when it speaks the same one. */
export const locale = () =>
  globalThis.navigator?.language?.split("-")[0] === language() ? navigator.language : language();

/**
 * Words that the portal or a plugin sent. The ones with a name or a number inside are found by
 * their shape, and what nobody knows stays as it came.
 */
export function heard(text: string): string {
  const ns = ["server", "interface", PLUGINS];
  if (i18next.exists(text, { ns })) {
    return i18next.t(text, { ns });
  }
  const known = (i18next.getResourceBundle(language(), "server") ?? {}) as Record<string, string>;
  for (const shape of Object.keys(known).filter((one) => one.includes("{{"))) {
    const names = [...shape.matchAll(/{{(\w+)}}/g)].map(([, name]) => name);
    const parts = shape.split(/{{\w+}}/).map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
    const found = new RegExp(`^${parts.join("(.+?)")}$`, "s").exec(text);
    if (found) {
      return i18next.t(shape, { ns: "server", ...Object.fromEntries(names.map((name, at) => [name, found[at + 1]])) });
    }
  }
  return text;
}

/** Adds the words of a plugin in a language. What is known already stays as it is. */
export function learn(tag: Language, words: unknown) {
  const known = (i18next.getResourceBundle(tag, PLUGINS) ?? {}) as Record<string, string>;
  const added = Object.entries(words && typeof words === "object" ? words : {}).filter(
    ([english, text]) => typeof text === "string" && !Object.hasOwn(known, english),
  );
  if (added.length > 0) {
    i18next.addResourceBundle(tag, PLUGINS, { ...known, ...Object.fromEntries(added) }, true, true);
    i18next.emit("languageChanged", i18next.language);
  }
}

/** What this device spoke last, or what the browser asks for. */
export function preferred(): Language {
  const kept = localStorage.getItem(KEPT);
  if (isKnown(kept)) {
    return kept;
  }
  return navigator.languages.map((tag) => tag.split("-")[0]).find(isKnown) ?? "en";
}

/** Changes the language, and keeps a chosen one for the next visit. Only the one that is spoken is loaded. */
export async function speak(next: string | null | undefined, isChosen = true): Promise<void> {
  const tag = isKnown(next) ? next : "en";
  if (tag !== "en" && !i18next.hasResourceBundle(tag, "interface")) {
    const words = await files[`./${tag}.json`]();
    i18next.addResourceBundle(tag, "interface", words.interface);
    i18next.addResourceBundle(tag, "server", words.server);
  }
  await i18next.changeLanguage(tag);
  document.documentElement.lang = tag;
  if (isChosen) {
    localStorage.setItem(KEPT, tag);
  }
}

/** Calls back after every change of the language. */
export function onLanguage(listener: () => void) {
  i18next.on("languageChanged", listener);
  return () => i18next.off("languageChanged", listener);
}
