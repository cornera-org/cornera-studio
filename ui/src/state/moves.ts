import { Signal } from "../plot/signal.ts";
import { axisLength, cursor, range, shownAxis, shownLaps, useStudio } from "./studio.ts";

/** Moving the cursor and the view. Every way to do it ends up here. */

/** Closer than this shows nothing more. */
const SMALLEST = { distance: 20, time: 0.5 };
const ZOOM_LIMIT = 20;

/** The cursor stays when the pointer leaves or moves on. */
export const pinned = new Signal(false);
/** Secondary reference cursor (A) for Δ measurement against the main cursor (B). */
export const datum = new Signal<number | null>(null);
/** Whether there is a previous zoom level to return to. */
export const canZoomBack = new Signal(false);

const zoomStack: (readonly [number, number] | null)[] = [];
let lastWheelPush = 0;

function sameRange(
  a: readonly [number, number] | null,
  b: readonly [number, number] | null,
): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return Math.abs(a[0] - b[0]) < 1e-4 && Math.abs(a[1] - b[1]) < 1e-4;
}

function pushZoom(snapshot: readonly [number, number] | null) {
  if (zoomStack.length > 0 && sameRange(zoomStack.at(-1) ?? null, snapshot)) return;
  zoomStack.push(snapshot ? [snapshot[0], snapshot[1]] : null);
  if (zoomStack.length > ZOOM_LIMIT) zoomStack.shift();
  canZoomBack.set(zoomStack.length > 0);
}

export function clearZoomHistory() {
  zoomStack.length = 0;
  canZoomBack.set(false);
}

export function zoomBack(): boolean {
  if (zoomStack.length === 0) return false;
  const previous = zoomStack.pop() ?? null;
  canZoomBack.set(zoomStack.length > 0);
  range.set(previous);
  return true;
}

export function isPinned() {
  return pinned.get();
}

export function pin(on = !pinned.get()) {
  pinned.set(on);
}

export function setDatum(place: number | null) {
  if (place === null) {
    datum.set(null);
    return;
  }
  const length = axisLength(useStudio.getState());
  if (length > 0) datum.set(Math.max(0, Math.min(length, place)));
  else datum.set(Math.max(0, place));
}

/** Drops or clears the datum cursor at the current cursor (or view midpoint). */
export function markDatum() {
  const place = cursor.get();
  const current = datum.get();
  if (place === null) {
    if (current !== null) setDatum(null);
    else {
      const [from, to] = view();
      setDatum((from + to) / 2);
    }
    return;
  }
  if (current !== null && Math.abs(current - place) < 1e-3) setDatum(null);
  else setDatum(place);
}

/** Zooms the view into the span between datum (A) and cursor (B). */
export function zoomDatum(): boolean {
  const a = datum.get();
  const b = cursor.get();
  if (a === null || b === null || Math.abs(a - b) <= 1e-3) return false;
  showPart(Math.min(a, b), Math.max(a, b));
  return true;
}

/** Follows the pointer, unless it is pinned. */
export function pointAt(place: number | null) {
  if (!pinned.get() && place !== null) moveTo(place);
}

export function moveTo(place: number) {
  const length = axisLength(useStudio.getState());
  if (length > 0) cursor.set(Math.max(0, Math.min(length, place)));
}

export function view(): readonly [number, number] {
  return range.get() ?? [0, axisLength(useStudio.getState())];
}

function setView(from: number, to: number, record = false) {
  const length = axisLength(useStudio.getState());
  const size = to - from;
  if (size >= length) {
    if (record && range.get() !== null) pushZoom(range.get());
    range.set(null);
    return;
  }
  const start = Math.max(0, Math.min(length - size, from));
  const now = range.get();
  if (now?.[0] !== start || now[1] !== start + size) {
    if (record) pushZoom(now);
    range.set([start, start + size]);
  }
}

export function zoom(factor: number, around?: number) {
  const [from, to] = view();
  const smallest = SMALLEST[useStudio.getState().axis];
  const size = Math.max(smallest, (to - from) * factor);
  const at = around ?? cursor.get() ?? (from + to) / 2;
  const part = (at - from) / (to - from);
  const now = Date.now();
  const record = now - lastWheelPush > 450;
  lastWheelPush = now;
  setView(at - part * size, at + (1 - part) * size, record);
}

export function pan(by: number) {
  const [from, to] = view();
  setView(from + by, to + by, false);
}

/** Shows a part, with a bit around it. */
export function showPart(from: number, to: number) {
  const margin = (to - from) * 0.08;
  setView(from - margin, to + margin, true);
}

export function fit() {
  if (range.get() !== null) pushZoom(range.get());
  range.set(null);
}

/** Brings the cursor back into the view. */
function follow(place: number) {
  const [from, to] = view();
  if (place < from || place > to) pan(place - (from + to) / 2);
}

/** Moves the cursor by a thousandth of the view, or by many of them. */
export function nudge(steps: number) {
  const [from, to] = view();
  const place = (cursor.get() ?? from) + ((to - from) / 1000) * steps;
  pin(true);
  moveTo(place);
  follow(cursor.get() ?? place);
}

/** To the slowest place of the next corner, or of the one before. */
export function nextCorner(step: 1 | -1) {
  const state = useStudio.getState();
  const [first] = shownLaps(state);
  const corners = (first && state.details[first.session]?.track?.corners) ?? [];
  const now = cursor.get() ?? 0;
  const places = corners.map((it) => it.at);
  const next =
    step > 0 ? places.find((it) => it > now + 0.5) : places.findLast((it) => it < now - 0.5);
  const place = next ?? (step > 0 ? places[0] : places.at(-1));
  if (place === undefined) return;
  pin(true);
  moveTo(place);
  follow(place);
}

/** Moves the cursor to the start or end of the current view (or of the lap if already there). */
export function jumpEdge(end: boolean) {
  const [from, to] = view();
  const edge = end ? to : from;
  const now = cursor.get();
  const length = axisLength(useStudio.getState());
  const target = now !== null && Math.abs(now - edge) < 1e-3 ? (end ? length : 0) : edge;
  pin(true);
  moveTo(target);
  follow(target);
}

/** Zooms the view into the corner at the cursor (or the nearest one). */
export function zoomCorner() {
  const state = useStudio.getState();
  if (shownAxis(state) !== "distance") return;
  const [first] = shownLaps(state);
  const corners = (first && state.details[first.session]?.track?.corners) ?? [];
  if (corners.length === 0) return;
  const place = cursor.get();
  let index = 0;
  if (place !== null) {
    const inside = corners.findLastIndex((it) => it.from <= place);
    if (inside >= 0) index = inside;
    else {
      let best = Number.POSITIVE_INFINITY;
      corners.forEach((it, at) => {
        const dist = Math.abs(it.at - place);
        if (dist < best) {
          best = dist;
          index = at;
        }
      });
    }
  }
  const corner = corners[index];
  if (!corner) return;
  const end = corners[index + 1]?.from ?? axisLength(state);
  showPart(corner.from, end);
  pin(true);
  moveTo(corner.at);
}

let prevSession = useStudio.getState().session;
let prevAxis = useStudio.getState().axis;
let prevWhole = useStudio.getState().laps.some((it) => it.lap === 0);

useStudio.subscribe((state) => {
  const whole = state.laps.some((it) => it.lap === 0);
  if (state.session !== prevSession || state.axis !== prevAxis || whole !== prevWhole) {
    prevSession = state.session;
    prevAxis = state.axis;
    prevWhole = whole;
    datum.set(null);
    clearZoomHistory();
  }
});
