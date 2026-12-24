import { axisLength, cursor, range, shownLaps, useStudio } from "./studio.ts";

/** Moving the cursor and the view. Every way to do it ends up here. */

/** Closer than this shows nothing more. */
const SMALLEST = { distance: 20, time: 0.5 };

/** The cursor stays when the pointer leaves or moves on. */
let pinned = false;

export function isPinned() {
  return pinned;
}

export function pin(on = !pinned) {
  pinned = on;
}

/** Follows the pointer, unless it is pinned. */
export function pointAt(place: number | null) {
  if (!pinned && place !== null) moveTo(place);
}

export function moveTo(place: number) {
  const length = axisLength(useStudio.getState());
  if (length > 0) cursor.set(Math.max(0, Math.min(length, place)));
}

export function view(): readonly [number, number] {
  return range.get() ?? [0, axisLength(useStudio.getState())];
}

function setView(from: number, to: number) {
  const length = axisLength(useStudio.getState());
  const size = to - from;
  if (size >= length) {
    range.set(null);
    return;
  }
  const start = Math.max(0, Math.min(length - size, from));
  const now = range.get();
  if (now?.[0] !== start || now[1] !== start + size) range.set([start, start + size]);
}

export function zoom(factor: number, around?: number) {
  const [from, to] = view();
  const smallest = SMALLEST[useStudio.getState().axis];
  const size = Math.max(smallest, (to - from) * factor);
  const at = around ?? cursor.get() ?? (from + to) / 2;
  const part = (at - from) / (to - from);
  setView(at - part * size, at + (1 - part) * size);
}

export function pan(by: number) {
  const [from, to] = view();
  setView(from + by, to + by);
}

/** Shows a part, with a bit around it. */
export function showPart(from: number, to: number) {
  const margin = (to - from) * 0.08;
  setView(from - margin, to + margin);
}

export function fit() {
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
