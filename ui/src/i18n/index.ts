import type { Catalog, Problem } from "../service/types.ts";
import { de } from "./de.ts";
import { type Dictionary, en } from "./en.ts";
import { es } from "./es.ts";
import { fr } from "./fr.ts";
import { it } from "./it.ts";

export type { Dictionary };
export const dictionaries = { en, fr, de, it, es };
export type Language = keyof typeof dictionaries;
export const languages: Record<Language, string> = {
  en: "English",
  fr: "Français",
  de: "Deutsch",
  it: "Italiano",
  es: "Español",
};

export function systemLanguage(): Language {
  const found = navigator.languages.map((it) => it.slice(0, 2)).find((it) => it in dictionaries);
  return (found as Language | undefined) ?? "en";
}

/** The name of a channel, in a language or else in English. */
export function channelName(
  catalog: Catalog,
  id: string,
  language: string,
  recorded?: string | null,
): string {
  const names = catalog.channels[id]?.name;
  const known = names?.[language] ?? names?.en ?? recorded;
  if (known) return known;
  const last = id.slice(id.indexOf(".") + 1).replaceAll("_", " ");
  return last.charAt(0).toUpperCase() + last.slice(1);
}

export function problemText(problem: Problem, text: Dictionary): string {
  const { problems } = text;
  const unit = (it: string) => it || problems.plain;
  switch (problem.kind) {
    case "unexpected":
    case "unknown_unit":
      return problems[problem.kind](problem.text);
    case "unknown_function":
    case "missing_channel":
    case "circle":
      return problems[problem.kind](problem.name);
    case "not_a_number":
      return problems.not_a_number(problem.function);
    case "arguments":
      return problems.arguments(problem.function, problem.wanted);
    case "units":
      return problems.units(unit(problem.left), unit(problem.right));
    case "wants_unit":
      return problems.wants_unit(problem.function, unit(problem.wanted), unit(problem.found));
    default:
      return problems[problem.kind];
  }
}
