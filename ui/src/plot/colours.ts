import { Signal } from "./signal.ts";

/** The colours of the theme, for canvases. Changes with the theme. */
const names = [
  "ground",
  "surface",
  "line",
  "text",
  "muted",
  "accent",
  "good",
  "bad",
  "plot",
  "grid",
  "lap-0",
  "lap-1",
  "lap-2",
  "lap-3",
  "lap-4",
  "lap-5",
] as const;

/** For numbers on canvases. */
export const FONT = '500 12px "JetBrains Mono", ui-monospace, monospace';

export type ColourName = (typeof names)[number];

function read(): Record<ColourName, string> {
  const style = getComputedStyle(document.documentElement);
  return Object.fromEntries(
    names.map((name) => [name, style.getPropertyValue(`--${name}`).trim()]),
  ) as Record<ColourName, string>;
}

/** Empty until the theme is there. */
export const colours = new Signal(
  Object.fromEntries(names.map((name) => [name, ""])) as Record<ColourName, string>,
);

export function refreshColours() {
  colours.set(read());
}

const LAPS = 6;

export function lapColour(index: number): ColourName {
  // The first one is for the reference alone.
  return `lap-${index < LAPS ? index : 1 + ((index - 1) % (LAPS - 1))}` as ColourName;
}

/** From cold to hot, for a channel along the track. Reads well on both themes
 * and with colour blindness. */
const RAMP = [
  [59, 76, 192],
  [62, 140, 220],
  [70, 190, 190],
  [240, 200, 80],
  [240, 130, 50],
  [215, 40, 45],
] as const;

export function ramp(part: number): string {
  const position = Math.max(0, Math.min(1, part)) * (RAMP.length - 1);
  const index = Math.min(Math.floor(position), RAMP.length - 2);
  const [from, to] = [RAMP[index], RAMP[index + 1]] as [readonly number[], readonly number[]];
  const mix = from.map((it, at) => Math.round(it + ((to[at] ?? it) - it) * (position - index)));
  return `rgb(${mix.join(" ")})`;
}
