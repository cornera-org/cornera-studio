import { lapTime } from "./i18n/format.ts";
import {
  configureTile,
  currentSheet,
  historyState,
  redo,
  removeTile,
  toggleSatelliteOnSheet,
  undo,
} from "./layout/edit.ts";
import { tiles } from "./layout/tree.ts";
import { toggleMaximizeTile } from "./layout/workbench.tsx";
import { type Choice, choose, closeChooser, isChoosing } from "./parts/chooser.tsx";
import { closeShortcuts, MAC, openShortcuts, toggleShortcuts } from "./parts/shortcuts.tsx";
import { chooseReference } from "./screens/laps.tsx";
import { dayText, sessionTitle } from "./screens/names.ts";
import { bestLap, duration } from "./state/laps.ts";
import {
  canZoomBack,
  datum,
  fit,
  jumpEdge,
  markDatum,
  nextCorner,
  nudge,
  pan,
  pin,
  setDatum,
  view,
  zoom,
  zoomBack,
  zoomCorner,
  zoomDatum,
} from "./state/moves.ts";
import { cyclePlaybackRate, playing, stopPlayback, togglePlayback } from "./state/playback.ts";
import {
  currentWorkbook,
  cursor,
  fitText,
  open,
  type Screen,
  saveSettings,
  setAxis,
  show,
  shownLaps,
  text,
  toggleLap,
  useStudio,
} from "./state/studio.ts";
import { chooseChannel } from "./tiles/channels.ts";
import { otherPanes, type TracesSettings } from "./tiles/traces.tsx";

export const SCREEN_ORDER: readonly Screen[] = [
  "library",
  "laps",
  "channels",
  "maths",
  "tracks",
  "settings",
];

let chordTimer = 0;

export function clearChord() {
  if (typeof window !== "undefined") window.clearTimeout(chordTimer);
  if (useStudio.getState().chord !== null) useStudio.setState({ chord: null });
}

export function go(screen: Screen) {
  useStudio.setState({ screen, editing: false, maximized: null });
}

export function openSheet(sheet: string) {
  useStudio.setState({ sheet, screen: "laps", selected: null, maximized: null });
}

export function toggleExtrema() {
  useStudio.setState(({ showExtrema }) => ({ showExtrema: !showExtrema }));
}

/** Moves to the previous or next worksheet, wrapping around. */
export function stepSheet(by: 1 | -1) {
  const state = useStudio.getState();
  const { sheets } = currentWorkbook(state);
  if (sheets.length < 2) return;
  const at = sheets.findIndex((it) => it.id === state.sheet);
  const index = (Math.max(at, 0) + by + sheets.length) % sheets.length;
  const next = sheets[index];
  if (next) openSheet(next.id);
}

export function toggleSidebar() {
  useStudio.setState(({ sidebarOpen }) => ({ sidebarOpen: !sidebarOpen }));
}

export function toggleTheme() {
  const current =
    typeof document !== "undefined" ? document.documentElement.dataset.theme : undefined;
  const light = current ? current === "light" : useStudio.getState().settings.theme === "light";
  saveSettings({ theme: light ? "dark" : "light" });
}

/** Toggles between showing the whole session and comparing individual laps. */
export function toggleWholeSession() {
  const state = useStudio.getState();
  const { session } = state;
  if (!session) return;
  const whole = state.laps.some((it) => it.lap === 0);
  if (!whole) {
    show([{ session, lap: 0 }]);
    return;
  }
  const detail = state.details[session];
  const best = bestLap(detail);
  if (!detail || best === null) return;
  const others = detail.laps.filter((it) => it.number !== best);
  const next = others.sort((a, b) => a.end - a.start - (b.end - b.start))[0];
  show([{ session, lap: next?.number ?? best }]);
}

/** Adds a pane to the first traces of the worksheet. */
export async function addChannel() {
  const all = tiles(currentSheet()?.layout ?? null);
  const { selected } = useStudio.getState();
  const traces = all.filter((it) => it.type === "traces");
  const target = traces.find((it) => it.id === selected) ?? traces[0];
  if (!target) return;
  const channel = await chooseChannel(true);
  if (!channel) return;
  const settings = target.settings as unknown as TracesSettings;
  const panes = [...settings.panes, ...otherPanes(useStudio.getState(), settings)];
  configureTile(target.id, { panes: [...panes, { channels: [channel], height: 1 }] });
}

/** Steps through the laps of the session. */
export function stepLap(by: 1 | -1) {
  const state = useStudio.getState();
  const last = shownLaps(state).at(-1);
  const laps = last ? (state.details[last.session]?.laps ?? []) : [];
  const at = laps.findIndex((it) => it.number === last?.lap);
  const next = laps[at + by];
  if (last && next) show([{ session: last.session, lap: next.number }]);
}

export function toggleAxis() {
  setAxis(useStudio.getState().axis === "distance" ? "time" : "distance");
}

/** Everything that can be searched for. */
export async function openPalette() {
  const state = useStudio.getState();
  const words = text(state);
  const actions = new Map<string, () => void>();
  const choices: Choice[] = [];
  const add = (choice: Choice, action: () => void) => {
    choices.push(choice);
    actions.set(choice.id, action);
  };
  if (state.session) {
    add({ id: "axis", text: `${words.view.distance} / ${words.view.time}`, key: "D" }, toggleAxis);
    add({ id: "fit", text: fitText(state), key: "F" }, fit);
    if (canZoomBack.get()) {
      add({ id: "zoomBack", text: words.view.zoomBack, key: "⌫" }, () => {
        zoomBack();
      });
    }
    add({ id: "zoomCorner", text: words.view.zoomCorner, key: "Z" }, zoomCorner);
    add(
      {
        id: "datum",
        text: datum.get() !== null ? words.view.clearDatum : words.view.setDatum,
        key: "M",
      },
      markDatum,
    );
    if (datum.get() !== null && cursor.get() !== null) {
      add({ id: "zoomDatum", text: words.view.zoomDatum, key: "↵" }, () => {
        zoomDatum();
      });
    }
    add(
      { id: "play", text: playing.get() ? words.view.pause : words.view.play, key: "P" },
      togglePlayback,
    );
    add(
      {
        id: "maximize",
        text: state.maximized ? words.view.restore : words.view.maximize,
        key: "X",
      },
      toggleMaximizeTile,
    );
    add({ id: "extrema", text: words.view.extrema, key: "V" }, toggleExtrema);
    add({ id: "satellite", text: words.tile.satellite, key: "S" }, () => {
      toggleSatelliteOnSheet();
    });
    add({ id: "whole", text: words.laps.whole, key: "W" }, toggleWholeSession);
    add({ id: "sidebar", text: words.view.sidebar, key: "B" }, toggleSidebar);
    add({ id: "channel", text: words.tile.addChannel, key: "C" }, () => void addChannel());
    add({ id: "edit", text: words.view.edit, key: "E" }, () =>
      useStudio.setState({ editing: true, screen: "laps", maximized: null }),
    );
    add({ id: "reference", text: `${words.laps.compareWith}…`, key: "R" }, () => {
      void chooseReference();
    });
    const history = historyState.get();
    if (history.canUndo) {
      add({ id: "undo", text: words.common.undo, key: MAC ? "⌘ Z" : "Ctrl Z" }, undo);
    }
    if (history.canRedo) {
      add({ id: "redo", text: words.common.redo, key: MAC ? "⌘ ⇧ Z" : "Ctrl ⇧ Z" }, redo);
    }
  }
  add({ id: "theme", text: words.settings.switchTheme }, toggleTheme);
  add({ id: "shortcuts", text: words.shortcuts.title, key: "?" }, openShortcuts);
  SCREEN_ORDER.forEach((id, index) => {
    add({ id: `go/${id}`, text: words.screens[id], key: `G ${index + 1}` }, () => go(id));
  });
  currentWorkbook(state).sheets.forEach((sheet, index) => {
    add(
      {
        id: `sheet/${sheet.id}`,
        text: sheet.name,
        hint: words.workbook.title,
        key: index < 9 ? String(index + 1) : undefined,
      },
      () => openSheet(sheet.id),
    );
  });
  const { session } = state;
  for (const lap of (session && state.details[session]?.laps) || []) {
    const name = `${words.common.lap} ${lap.number}`;
    add({ id: `lap/${lap.number}`, text: name, hint: lapTime(duration(lap)) }, () => {
      if (session) toggleLap({ session, lap: lap.number });
    });
  }
  for (const it of Object.values(state.sessions).sort((a, b) => b.created - a.created)) {
    const hint = dayText(it.created);
    add({ id: `session/${it.id}`, text: sessionTitle(it), hint }, () => void open(it.id));
  }
  const id = await choose(words.palette.hint, choices);
  if (id) actions.get(id)?.();
}

export const typing = (target: EventTarget | null) =>
  typeof HTMLElement !== "undefined" &&
  target instanceof HTMLElement &&
  target.closest("input, textarea, select") !== null;

export function hasOverlay() {
  return (
    isChoosing() ||
    useStudio.getState().shortcutsOpen ||
    (typeof document !== "undefined" && document.querySelector(".shade, .menu") !== null)
  );
}

/** Keys that work wherever people do not write. */
export function onKey(event: KeyboardEvent) {
  const command = event.ctrlKey || event.metaKey;
  const lower = event.key.toLowerCase();
  if (command && lower === "k") {
    event.preventDefault();
    clearChord();
    if (isChoosing()) closeChooser();
    else void openPalette();
    return;
  }
  if (
    useStudio.getState().shortcutsOpen &&
    !typing(event.target) &&
    !command &&
    !event.altKey &&
    event.key === "?"
  ) {
    event.preventDefault();
    closeShortcuts();
    return;
  }
  if (hasOverlay() || typing(event.target)) return;

  if (useStudio.getState().chord === "g") {
    clearChord();
    const digit =
      /^Digit([1-6])$/.exec(event.code)?.[1] ?? (/^[1-6]$/.test(event.key) ? event.key : undefined);
    if (digit) {
      event.preventDefault();
      const target = SCREEN_ORDER[Number(digit) - 1];
      if (target) go(target);
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      return;
    }
  }

  if (!command && !event.altKey && event.key === "?") {
    event.preventDefault();
    toggleShortcuts();
    return;
  }
  if (!command && !event.altKey && !event.shiftKey && lower === "g") {
    event.preventDefault();
    useStudio.setState({ chord: "g" });
    if (typeof window !== "undefined") {
      window.clearTimeout(chordTimer);
      chordTimer = window.setTimeout(clearChord, 900);
    }
    return;
  }
  if (!command && !event.altKey && event.key === "/" && typeof document !== "undefined") {
    const input = document.querySelector<HTMLInputElement>("[data-search]");
    if (input) {
      event.preventDefault();
      input.focus();
      input.select();
      return;
    }
  }

  const state = useStudio.getState();
  if (state.screen === "tracks") {
    if (!command && !event.altKey && lower === "s") {
      event.preventDefault();
      saveSettings({ satellite: !state.settings.satellite });
    }
    return;
  }
  if (state.screen !== "laps") return;

  if (command && lower === "z") {
    event.preventDefault();
    if (event.shiftKey) redo();
    else undo();
    return;
  }
  if (command && lower === "y") {
    event.preventDefault();
    redo();
    return;
  }
  if (command) return;

  const width = () => {
    const [from, to] = view();
    return to - from;
  };
  const many = event.shiftKey ? 10 : 1;
  const keys: Record<string, () => void> = {
    ArrowLeft: () => (event.altKey ? pan(-width() / 10) : nudge(-many)),
    ArrowRight: () => (event.altKey ? pan(width() / 10) : nudge(many)),
    ArrowUp: () => stepLap(-1),
    ArrowDown: () => stepLap(1),
    Home: () => jumpEdge(false),
    End: () => jumpEdge(true),
    PageUp: () => stepSheet(-1),
    PageDown: () => stepSheet(1),
    " ": () => pin(),
    "+": () => zoom(0.7),
    "=": () => zoom(0.7),
    "-": () => zoom(1 / 0.7),
    "[": () => nextCorner(-1),
    "]": () => nextCorner(1),
    "0": fit,
    f: fit,
    z: zoomCorner,
    m: markDatum,
    p: () => (event.shiftKey ? cyclePlaybackRate() : togglePlayback()),
    x: () => {
      if (!useStudio.getState().editing) toggleMaximizeTile();
    },
    v: toggleExtrema,
    d: toggleAxis,
    s: () => {
      toggleSatelliteOnSheet();
    },
    b: toggleSidebar,
    w: toggleWholeSession,
    r: () => void chooseReference(),
    c: () => void addChannel(),
    e: () =>
      useStudio.setState(({ editing }) => ({
        editing: !editing,
        selected: null,
        maximized: null,
      })),
    Escape: () => {
      const current = useStudio.getState();
      if (current.editing) useStudio.setState({ editing: false, selected: null });
      else if (current.maximized) useStudio.setState({ maximized: null });
      else if (playing.get()) stopPlayback();
      else if (datum.get() !== null) setDatum(null);
      else pin(false);
    },
  };
  if (event.key === "Enter" && datum.get() !== null && cursor.get() !== null) {
    event.preventDefault();
    zoomDatum();
    return;
  }
  if ((event.key === "Delete" || event.key === "Backspace") && state.editing && state.selected) {
    event.preventDefault();
    removeTile(state.selected);
    useStudio.setState({ selected: null });
    return;
  }
  if (event.key === "Backspace" && !state.editing && canZoomBack.get()) {
    event.preventDefault();
    zoomBack();
    return;
  }
  const direct = keys[event.key] ?? keys[lower];
  if (direct) {
    event.preventDefault();
    direct();
    return;
  }
  const { sheets } = currentWorkbook(state);
  const sheet = /^[1-9]$/.test(event.key) ? sheets[Number(event.key) - 1] : undefined;
  if (sheet) {
    event.preventDefault();
    openSheet(sheet.id);
  }
}
