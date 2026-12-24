import type { TileKind } from "./kinds.ts";
import { map } from "./map.tsx";
import { histogram, scatter, values } from "./plots.tsx";
import { corners, laps, notes, report, sectors, summary } from "./tables.tsx";
import { traces } from "./traces.tsx";

const KINDS = {
  traces,
  map,
  laps,
  sectors,
  corners,
  summary,
  report,
  histogram,
  scatter,
  values,
  notes,
};

export type KindName = keyof typeof KINDS;

export const kindNames = Object.keys(KINDS) as KindName[];

/** Nothing for a kind from a newer version. Each kind only gets the settings
 * that it made itself, so they fit. */
export function kindOf(name: string): TileKind<Record<string, unknown>> | undefined {
  return (KINDS as unknown as Record<string, TileKind<Record<string, unknown>>>)[name];
}
