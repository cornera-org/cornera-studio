import type { SessionDetail } from "../service/types.ts";

/** A lap of a session. 0 is the whole session. */
export interface LapRef {
  session: string;
  lap: number;
}

export type Axis = "distance" | "time";

/** A lap on the screen. */
export interface ShownLap extends LapRef {
  /** Which colour it has: 0 is the reference. */
  colour: number;
}

export function sameLap(a: LapRef | null | undefined, b: LapRef | null | undefined): boolean {
  return a?.session === b?.session && a?.lap === b?.lap;
}

export function lapKey(ref: LapRef): string {
  return `${ref.session}/${ref.lap}`;
}

export function duration(lap: { start: number; end: number }): number {
  return lap.end - lap.start;
}

export function bestLap(detail: SessionDetail | undefined): number | null {
  let best = null;
  for (const lap of detail?.laps ?? []) {
    if (!best || duration(lap) < duration(best)) best = lap;
  }
  return best?.number ?? null;
}

/** The best time of each sector, and their sum. */
export function theoreticalBest(details: (SessionDetail | undefined)[]) {
  const best: number[] = [];
  for (const lap of details.flatMap((it) => it?.laps ?? [])) {
    lap.sectors.forEach((time, index) => {
      best[index] = Math.min(best[index] ?? Number.POSITIVE_INFINITY, time);
    });
  }
  return { sectors: best, total: best.length > 0 ? best.reduce((sum, it) => sum + it) : null };
}
