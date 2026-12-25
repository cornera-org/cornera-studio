import type { Line } from "../plot/line.ts";
import { Signal } from "../plot/signal.ts";
import { lineOf } from "../service/lines.ts";
import { duration } from "./laps.ts";
import { moveTo, pin, view } from "./moves.ts";
import { axisLength, cursor, lapOf, shownAxis, shownLaps, useStudio } from "./studio.ts";

export const PLAYBACK_RATES = [0.25, 0.5, 1, 2] as const;

export const playing = new Signal(false);
export const playbackRate = new Signal<number>(1);

let frame = 0;
let lastTime = 0;

/** Binary searches a monotonically increasing lap.time line to find distance at targetTime. */
export function distanceAtTime(lapTimeLine: Line, targetTime: number): number {
  const { values, step } = lapTimeLine;
  const last = values.length - 1;
  if (last <= 0) return 0;
  const firstVal = values[0] ?? 0;
  if (targetTime <= firstVal) return 0;
  const lastVal = values[last] ?? 0;
  if (targetTime >= lastVal) return lapTimeLine.length;
  let low = 0;
  let high = last;
  while (low + 1 < high) {
    const mid = (low + high) >> 1;
    const val = values[mid];
    if (val === undefined || Number.isNaN(val) || val <= targetTime) low = mid;
    else high = mid;
  }
  const a = values[low] ?? 0;
  const b = values[high] ?? a;
  if (Number.isNaN(a) || Number.isNaN(b) || b <= a) return low * step;
  const frac = Math.max(0, Math.min(1, (targetTime - a) / (b - a)));
  return Math.max(0, Math.min(lapTimeLine.length, (low + frac) * step));
}

/** Advances the cursor inside `[from, to]` in real time (wrapping back to `from` at `to`). */
export function advancePlace(
  current: number,
  dtSeconds: number,
  rate: number,
  axis: "distance" | "time",
  from: number,
  to: number,
  lapTimeLine: Line | null | undefined,
  lapDurationSeconds: number,
  totalLength: number,
): number {
  if (to <= from) return from;
  const start = current < from || current >= to ? from : current;
  let next: number;
  if (axis === "time") {
    next = start + dtSeconds * rate;
  } else if (lapTimeLine && lapTimeLine.values.length > 1) {
    const tNow = lapTimeLine.at(start);
    next =
      tNow === null
        ? start + dtSeconds * rate * (totalLength / Math.max(1, lapDurationSeconds))
        : distanceAtTime(lapTimeLine, tNow + dtSeconds * rate);
    if (next <= start + 1e-6) {
      next = start + dtSeconds * rate * (totalLength / Math.max(1, lapDurationSeconds));
    }
  } else {
    next = start + dtSeconds * rate * (totalLength / Math.max(1, lapDurationSeconds));
  }
  if (next >= to) return from;
  return Math.max(from, Math.min(to, next));
}

function tick(now: number) {
  if (!playing.get()) return;
  const dt = lastTime > 0 ? Math.min(0.1, (now - lastTime) / 1000) : 0;
  lastTime = now;
  const state = useStudio.getState();
  const [first] = shownLaps(state);
  if (!first || state.screen !== "laps") {
    stopPlayback();
    return;
  }
  const axis = shownAxis(state);
  const [from, to] = view();
  const total = axisLength(state);
  const lap = lapOf(state, first);
  const lapSeconds = lap ? duration(lap) : (state.details[first.session]?.end ?? 60);
  const lapTimeLine = axis === "distance" ? lineOf(first, "distance", "lap.time") : null;
  const current = cursor.get() ?? from;
  const next = advancePlace(
    current,
    dt,
    playbackRate.get(),
    axis,
    from,
    to,
    lapTimeLine,
    lapSeconds,
    total,
  );
  pin(true);
  moveTo(next);
  frame = requestAnimationFrame(tick);
}

export function startPlayback() {
  if (playing.get()) return;
  const state = useStudio.getState();
  if (state.screen !== "laps" || shownLaps(state).length === 0) return;
  if (typeof requestAnimationFrame === "undefined") return;
  playing.set(true);
  lastTime = 0;
  const [from, to] = view();
  const now = cursor.get();
  if (now === null || now < from || now >= to) moveTo(from);
  pin(true);
  frame = requestAnimationFrame(tick);
}

export function stopPlayback() {
  if (typeof cancelAnimationFrame !== "undefined" && frame) cancelAnimationFrame(frame);
  frame = 0;
  lastTime = 0;
  if (playing.get()) playing.set(false);
}

export function togglePlayback() {
  if (playing.get()) stopPlayback();
  else startPlayback();
}

export function cyclePlaybackRate() {
  const current = playbackRate.get();
  const index = PLAYBACK_RATES.indexOf(current as (typeof PLAYBACK_RATES)[number]);
  const next = PLAYBACK_RATES[(index + 1) % PLAYBACK_RATES.length] ?? 1;
  playbackRate.set(next);
}

let prevScreen = useStudio.getState().screen;
let prevSession = useStudio.getState().session;

useStudio.subscribe((state) => {
  if (state.screen !== prevScreen || state.session !== prevSession) {
    prevScreen = state.screen;
    prevSession = state.session;
    if (playing.get()) stopPlayback();
  }
});
