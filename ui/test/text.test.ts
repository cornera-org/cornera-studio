import { expect, test } from "vitest";
import { en } from "../src/i18n/en.ts";
import { bytes, decimalsFor, lapTime, metres, number, signed } from "../src/i18n/format.ts";
import { dictionaries } from "../src/i18n/index.ts";
import { search } from "../src/parts/chooser.tsx";
import { formulaName } from "../src/screens/maths.tsx";

test("times and numbers", () => {
  expect(lapTime(97.6334)).toBe("1:37.633");
  expect(lapTime(59.9996)).toBe("1:00.000");
  expect(lapTime(933, 0)).toBe("15:33");
  expect([lapTime(3600, 0), lapTime(14141.77, 0)]).toEqual(["1:00:00", "3:55:42"]);
  expect(lapTime(31.5, 2)).toBe("31.50");
  expect(lapTime(null)).toBe("–");
  expect([number(-0.004, 2), number(-1.5, 1), number(Number.NaN, 1)]).toEqual([
    "0.00",
    "−1.5",
    "–",
  ]);
  expect([signed(0.31, 2), signed(-0.31, 2), signed(0, 2)]).toEqual(["+0.31", "−0.31", "0.00"]);
  expect([metres(850), metres(1250, 250)]).toEqual(["850 m", "1.25 km"]);
  expect([bytes(900), bytes(12_300), bytes(250e6)]).toEqual(["900 B", "12.3 kB", "250 MB"]);
  expect([decimalsFor(250), decimalsFor(3), decimalsFor(0)]).toEqual([0, 2, 0]);
});

test("the search puts names before what is behind them", () => {
  const choices = [
    { id: "lap/2", text: "Lap 2", hint: "1:56.130" },
    { id: "lap/3", text: "Lap 3", hint: "1:57.075" },
    { id: "oil", text: "Température d’huile" },
  ];
  expect(search(choices, "lap 3").map((it) => it.id)).toEqual(["lap/3", "lap/2"]);
  expect(search(choices, "temperature").map((it) => it.id)).toEqual(["oil"]);
  expect(search(choices, "")).toBe(choices);
  expect(search(choices, "nothing")).toEqual([]);
});

test("names of formulas can be used in others", () => {
  expect(formulaName(" Pression d'Été 2 ")).toBe("pression_d_ete_2");
  expect(formulaName("2nd gear")).toBe("x_2nd_gear");
  expect(formulaName("!!")).toBe("");
});

test("all languages have texts of the same kind", () => {
  const compare = (a: object, b: object, path: string) => {
    for (const [key, value] of Object.entries(a)) {
      const other = (b as Record<string, unknown>)[key];
      expect(typeof other, `${path}.${key}`).toBe(typeof value);
      if (typeof value === "object") compare(value, other as object, `${path}.${key}`);
    }
  };
  for (const [language, texts] of Object.entries(dictionaries)) {
    compare(en, texts, language);
    compare(texts, en, language);
  }
});
