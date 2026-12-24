import type { SessionDetail, SessionInfo } from "../service/types.ts";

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

/** The fastest time of all sessions. Those of a game do not count. */
export function record(sessions: SessionInfo[]): number | null {
  const times = sessions.filter((it) => !it.simulated).flatMap((it) => it.laps);
  return times.length > 0 ? Math.min(...times) : null;
}

/** The ones with laps on a track: real ones first, then the fastest. */
export function rivals(sessions: SessionInfo[], track: string | null | undefined): SessionInfo[] {
  const best = (it: SessionInfo) => Math.min(...it.laps);
  return sessions
    .filter((it) => it.track === track && it.laps.length > 0)
    .sort((a, b) => Number(a.simulated) - Number(b.simulated) || best(a) - best(b));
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
