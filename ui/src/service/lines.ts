import { Line, parseLines } from "../plot/line.ts";
import { type Axis, type LapRef, lapKey } from "../state/laps.ts";
import { revision } from "../state/studio.ts";
import { ask } from "./client.ts";

/** Time lost against the reference so far. The interface works it out itself,
 * so that another reference needs nothing from the service. */
export const DELTA = "lap.delta";

/** Lines that are kept, in bytes. */
const ROOM = 300 << 20;

interface Lap {
  ref: LapRef;
  axis: Axis;
  /** Nothing is a channel that the session does not have. */
  lines: Map<string, Line | null>;
  wanted: Set<string>;
  bytes: number;
}

const laps = new Map<string, Lap>();
const deltas = new Map<string, Line | null>();
const listeners = new Set<() => void>();
let sending = false;

function lapFor(ref: LapRef, axis: Axis): Lap {
  const key = `${lapKey(ref)}/${axis}`;
  let lap = laps.get(key);
  if (lap) laps.delete(key);
  else lap = { ref, axis, lines: new Map(), wanted: new Set(), bytes: 0 };
  // The last ones in the map are the last ones that were used.
  laps.set(key, lap);
  return lap;
}

function shrink() {
  let total = 0;
  for (const lap of laps.values()) total += lap.bytes;
  for (const [key, lap] of laps) {
    if (total <= ROOM) break;
    total -= lap.bytes;
    laps.delete(key);
  }
}

/** Everything that was asked for at the same time goes in one request. */
async function send() {
  sending = false;
  const asked = revision.get();
  const jobs = [...laps.values()].filter((it) => it.wanted.size > 0);
  await Promise.all(
    jobs.map(async (lap) => {
      const channels = [...lap.wanted];
      lap.wanted.clear();
      for (const channel of channels) lap.lines.set(channel, pending);
      const part = { lap: lap.ref.lap, axis: lap.axis, range: null };
      const bytes = await ask({ do: "series", id: lap.ref.session, part, channels }).catch(
        () => null,
      );
      if (asked !== revision.get()) return;
      const lines = bytes ? parseLines(bytes) : [];
      channels.forEach((channel, index) => {
        lap.lines.set(channel, lines[index] ?? null);
      });
      lap.bytes += bytes?.byteLength ?? 0;
      shrink();
      for (const listener of listeners) listener();
    }),
  );
}

/** Stands for a line that is on its way. */
const pending = new Line(1, new Float32Array(0));

function need(ref: LapRef, axis: Axis, channel: string): Line | null | undefined {
  const lap = lapFor(ref, axis);
  const line = lap.lines.get(channel);
  if (line === pending) return undefined;
  if (line === undefined) {
    lap.wanted.add(channel);
    if (!sending) {
      sending = true;
      queueMicrotask(send);
    }
  }
  return line;
}

/**
 * A channel over a lap. Nothing at all means that it is on its way: listen for
 * it. Null means that there is none.
 */
export function lineOf(
  ref: LapRef,
  axis: Axis,
  channel: string,
  reference?: LapRef,
): Line | null | undefined {
  if (channel !== DELTA) return need(ref, axis, channel);
  if (!reference) return null;
  const key = `${lapKey(ref)}/${lapKey(reference)}/${axis}`;
  const known = deltas.get(key);
  if (known !== undefined) return known;
  const theirs = need(reference, "distance", "lap.time");
  const own = need(ref, axis, axis === "distance" ? "lap.time" : "lap.distance");
  if (theirs === undefined || own === undefined) return undefined;
  const delta = theirs && own && difference(own, theirs, axis);
  if (deltas.size > 200) deltas.clear();
  deltas.set(key, delta);
  return delta;
}

/** `own` is the time at each place, or the place at each time. */
export function difference(own: Line, reference: Line, axis: Axis): Line {
  const values = own.values.map((value, index) => {
    if (axis === "distance") return value - (reference.at(index * own.step) ?? Number.NaN);
    return index * own.step - (reference.at(value) ?? Number.NaN);
  });
  return new Line(own.step, values);
}

/** Gets lines before anybody looks at them. */
export function prepare(ref: LapRef, axis: Axis, channels: string[]) {
  for (const channel of channels) {
    if (channel === DELTA) need(ref, "distance", "lap.time");
    else need(ref, axis, channel);
  }
}

/** Nothing is on its way. */
export function settled(): boolean {
  for (const lap of laps.values()) {
    if (lap.wanted.size > 0) return false;
    for (const line of lap.lines.values()) if (line === pending) return false;
  }
  return true;
}

export function onLines(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

revision.subscribe(() => {
  laps.clear();
  deltas.clear();
  for (const listener of listeners) listener();
});
