import { tiles } from "../layout/tree.ts";
import type { Axis, LapRef } from "../state/laps.ts";
import {
  attempt,
  currentWorkbook,
  load,
  shownAxis,
  shownLaps,
  useStudio,
} from "../state/studio.ts";
import type { Sheet } from "../state/workbook.ts";
import { kindOf } from "../tiles/registry.ts";
import { DELTA, prepare, settled } from "./lines.ts";

/**
 * Gets what people will probably look at next, while nothing else is going on:
 * the lap or session under the pointer, the laps next to the ones on the
 * screen, and the other worksheets.
 */

/** Quiet for this long, in milliseconds, before the first piece. */
const QUIET = 250;

/** Asks for all lines of a worksheet for a lap. */
function prepareSheet(sheet: Sheet | undefined, lap: LapRef, axis: Axis) {
  // Nothing to compare without a distance.
  const measured = lap.lap > 0 && useStudio.getState().details[lap.session]?.length != null;
  for (const tile of tiles(sheet?.layout ?? null)) {
    const needs = kindOf(tile.type)?.needs?.(tile.settings);
    const channels = needs?.channels.filter((it) => measured || it !== DELTA) ?? [];
    prepare(lap, needs?.time ? "time" : axis, channels);
  }
}

function sheets() {
  const state = useStudio.getState();
  const all = currentWorkbook(state).sheets;
  const open = all.find((it) => it.id === state.sheet) ?? all[0];
  return { open, others: all.filter((it) => it !== open) };
}

/** The pieces, the most useful one first. */
function plan(): (() => void)[] {
  const state = useStudio.getState();
  const axis = shownAxis(state);
  const shown = shownLaps(state);
  const { open, others } = sheets();
  const last = shown.at(-1);
  const pieces = others.map((sheet) => () => {
    for (const lap of shown) prepareSheet(sheet, lap, axis);
  });
  if (last && last.lap > 0) {
    const laps = state.details[last.session]?.laps ?? [];
    const at = laps.findIndex((it) => it.number === last.lap);
    const near = [laps[at + 1], laps[at - 1]].flatMap((it) => it ?? []);
    pieces.unshift(
      ...near.map(
        (it) => () => prepareSheet(open, { session: last.session, lap: it.number }, axis),
      ),
    );
  }
  return pieces;
}

let timer = 0;
let pieces: (() => void)[] = [];

function next() {
  // What people wait for goes first.
  if (settled()) pieces.shift()?.();
  if (pieces.length > 0) timer = window.setTimeout(next, 40);
}

function begin() {
  window.clearTimeout(timer);
  timer = window.setTimeout(() => {
    if (document.hidden) return;
    pieces = plan();
    next();
  }, QUIET);
}

export const ahead = {
  /** The pointer is on a session. */
  session(id: string) {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => void load(id).catch(() => {}), 120);
  },

  /** The pointer is on a lap. */
  lap(lap: LapRef) {
    prepareSheet(sheets().open, lap, shownAxis(useStudio.getState()));
  },

  /** Works for as long as laps are on the screen. */
  watch(): () => void {
    begin();
    const stop = useStudio.subscribe((state, before) => {
      const same =
        state.laps === before.laps &&
        state.reference === before.reference &&
        state.sheet === before.sheet &&
        state.axis === before.axis &&
        state.details === before.details;
      if (!same) begin();
    });
    return () => {
      window.clearTimeout(timer);
      pieces = [];
      stop();
    };
  },

  /** The newest session is the one that people usually want at first. */
  newest() {
    const sessions = Object.values(useStudio.getState().sessions);
    const newest = sessions.reduce<(typeof sessions)[number] | null>(
      (best, it) => (!best || it.created > best.created ? it : best),
      null,
    );
    if (newest) void attempt(load(newest.id));
  },
};
