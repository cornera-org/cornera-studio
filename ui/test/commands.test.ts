import { afterEach, beforeEach, expect, test } from "vitest";
import { clearChord, onKey, stepSheet, toggleSidebar, toggleTheme } from "../src/commands.ts";
import { en } from "../src/i18n/en.ts";
import { historyState, redo, setLayout, undo } from "../src/layout/edit.ts";
import { isSplit, tile } from "../src/layout/tree.ts";
import { Line } from "../src/plot/line.ts";
import {
  canZoomBack,
  clearZoomHistory,
  datum,
  isPinned,
  pin,
  setDatum,
  showPart,
} from "../src/state/moves.ts";
import { advancePlace, distanceAtTime } from "../src/state/playback.ts";
import { cursor, range, useStudio } from "../src/state/studio.ts";
import { defaultWorkbook } from "../src/state/workbook.ts";

function fire(key: string, init: Partial<KeyboardEvent> = {}) {
  let prevented = false;
  const event = {
    key,
    code: init.code ?? "",
    ctrlKey: init.ctrlKey ?? false,
    metaKey: init.metaKey ?? false,
    altKey: init.altKey ?? false,
    shiftKey: init.shiftKey ?? false,
    target: init.target ?? null,
    preventDefault() {
      prevented = true;
    },
  } as KeyboardEvent;
  onKey(event);
  return prevented;
}

const originalWindow = globalThis.window;

beforeEach(() => {
  // Stub minimal timers for chord/save debouncing in Node.
  globalThis.window = {
    setTimeout: () => 1,
    clearTimeout: () => {},
  } as unknown as Window & typeof globalThis;
  const book = defaultWorkbook(en);
  useStudio.setState({
    workbooks: [book],
    settings: {
      theme: "dark",
      language: "en",
      touch: false,
      satellite: false,
      updates: false,
      workbook: book.id,
    },
    screen: "laps",
    sheet: book.sheets[0]?.id ?? "",
    session: null,
    laps: [],
    reference: null,
    axis: "distance",
    editing: false,
    selected: null,
    sidebarOpen: true,
    shortcutsOpen: false,
    maximized: null,
    showExtrema: false,
    chord: null,
  });
  pin(false);
  setDatum(null);
  cursor.set(null);
  range.set(null);
  clearZoomHistory();
});

afterEach(() => {
  clearChord();
  globalThis.window = originalWindow;
});

test("G chord navigates between screens by number", () => {
  expect(fire("g")).toBe(true);
  expect(useStudio.getState().chord).toBe("g");
  expect(fire("3", { code: "Digit3" })).toBe(true);
  expect(useStudio.getState().chord).toBeNull();
  expect(useStudio.getState().screen).toBe("channels");

  fire("g");
  expect(fire("Escape")).toBe(true);
  expect(useStudio.getState().chord).toBeNull();
  expect(useStudio.getState().screen).toBe("channels");
});

test("shortcuts modal toggles with question mark and blocks other keys", () => {
  expect(fire("?")).toBe(true);
  expect(useStudio.getState().shortcutsOpen).toBe(true);
  expect(fire("d")).toBe(false);
  expect(useStudio.getState().axis).toBe("distance");
  expect(fire("?")).toBe(true);
  expect(useStudio.getState().shortcutsOpen).toBe(false);
});

test("sheet stepping wraps around and sidebar/axis/pin shortcuts work", () => {
  const sheets = useStudio.getState().workbooks[0]?.sheets ?? [];
  expect(useStudio.getState().sheet).toBe(sheets[0]?.id);
  stepSheet(-1);
  expect(useStudio.getState().sheet).toBe(sheets.at(-1)?.id);
  fire("PageDown");
  expect(useStudio.getState().sheet).toBe(sheets[0]?.id);

  fire("D");
  expect(useStudio.getState().axis).toBe("time");
  fire("b");
  expect(useStudio.getState().sidebarOpen).toBe(false);
  toggleSidebar();
  expect(useStudio.getState().sidebarOpen).toBe(true);
  fire(" ");
  expect(isPinned()).toBe(true);
  fire("Escape");
  expect(isPinned()).toBe(false);
});

test("undo and redo update workbook layout history", () => {
  const initial = useStudio.getState().workbooks[0]?.sheets[0]?.layout ?? null;
  setLayout(tile("notes", {}));
  expect(historyState.get().canUndo).toBe(true);
  expect(historyState.get().canRedo).toBe(false);
  undo();
  expect(useStudio.getState().workbooks[0]?.sheets[0]?.layout).toEqual(initial);
  expect(historyState.get().canRedo).toBe(true);
  redo();
  const afterRedo = useStudio.getState().workbooks[0]?.sheets[0]?.layout ?? null;
  expect(afterRedo && !isSplit(afterRedo) ? afterRedo.type : null).toBe("notes");
});

test("toggleTheme alternates between light and dark", () => {
  toggleTheme();
  expect(useStudio.getState().settings.theme).toBe("light");
  toggleTheme();
  expect(useStudio.getState().settings.theme).toBe("dark");
});

test("satellite key toggles map tiles on laps and tracks setting on tracks", () => {
  expect(fire("s")).toBe(true);
  const firstSheet = useStudio.getState().workbooks[0]?.sheets[0];
  expect(JSON.stringify(firstSheet?.layout)).toContain('"satellite":true');
  fire("s");
  const updatedSheet = useStudio.getState().workbooks[0]?.sheets[0];
  expect(JSON.stringify(updatedSheet?.layout)).toContain('"satellite":false');

  useStudio.setState({ screen: "tracks" });
  expect(fire("s")).toBe(true);
  expect(useStudio.getState().settings.satellite).toBe(true);
});

test("datum cursor drops, zooms to span, and clears before unpinning", () => {
  useStudio.setState({
    session: "s1",
    details: {
      s1: {
        id: "s1",
        length: 4000,
        end: 120,
        laps: [{ number: 1, start: 0, end: 120, sectors: [] }],
        channels: [],
        mistakes: [],
        track: null,
        origin: null,
      },
    } as never,
    laps: [{ session: "s1", lap: 1 }],
  });
  cursor.set(1000);
  pin(true);
  expect(fire("m")).toBe(true);
  expect(datum.get()).toBe(1000);
  cursor.set(1500);
  expect(fire("Enter")).toBe(true);
  const zoomed = range.get();
  expect(zoomed).not.toBeNull();
  expect(zoomed?.[0] ?? 9999).toBeLessThan(1000);
  expect(zoomed?.[1] ?? 0).toBeGreaterThan(1500);
  expect(canZoomBack.get()).toBe(true);
  // Esc clears datum first, keeping pin active until next Esc.
  expect(fire("Escape")).toBe(true);
  expect(datum.get()).toBeNull();
  expect(isPinned()).toBe(true);
  expect(fire("Escape")).toBe(true);
  expect(isPinned()).toBe(false);
  // Backspace restores previous zoom range.
  expect(fire("Backspace")).toBe(true);
  expect(range.get()).toBeNull();
  expect(canZoomBack.get()).toBe(false);
});

test("maximize and extrema shortcuts toggle cleanly and Escape restores", () => {
  expect(fire("v")).toBe(true);
  expect(useStudio.getState().showExtrema).toBe(true);
  expect(fire("x")).toBe(true);
  expect(useStudio.getState().maximized).not.toBeNull();
  expect(fire("Escape")).toBe(true);
  expect(useStudio.getState().maximized).toBeNull();
});

test("playback helpers interpolate distance from lap time and wrap at view end", () => {
  // 0m->0s, 10m->1s, 20m->3s (slower second segment)
  const times = new Line(10, new Float32Array([0, 1, 3]));
  expect(distanceAtTime(times, 0.5)).toBeCloseTo(5, 5);
  expect(distanceAtTime(times, 2)).toBeCloseTo(15, 5);
  expect(advancePlace(5, 0.5, 1, "distance", 0, 20, times, 3, 20)).toBeCloseTo(10, 5);
  expect(advancePlace(18, 2, 1, "distance", 0, 20, times, 3, 20)).toBe(0);
  expect(advancePlace(10, 0.5, 2, "time", 0, 30, null, 30, 30)).toBeCloseTo(11, 5);
  expect(advancePlace(29.5, 1, 1, "time", 10, 30, null, 30, 30)).toBe(10);
  // Ensure showPart pushes zoom history directly too.
  useStudio.setState({
    session: "s2",
    details: {
      s2: {
        id: "s2",
        length: 2000,
        end: 60,
        laps: [{ number: 1, start: 0, end: 60, sectors: [] }],
        channels: [],
        mistakes: [],
        track: null,
        origin: null,
      },
    } as never,
    laps: [{ session: "s2", lap: 1 }],
  });
  showPart(200, 600);
  expect(canZoomBack.get()).toBe(true);
});
