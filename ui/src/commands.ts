import { lapTime } from "./i18n/format.ts";
import { configureTile, currentSheet, undo } from "./layout/edit.ts";
import { tiles } from "./layout/tree.ts";
import { type Choice, choose } from "./parts/chooser.tsx";
import { chooseReference } from "./screens/laps.tsx";
import { dayText, sessionTitle } from "./screens/names.ts";
import { duration } from "./state/laps.ts";
import { fit, nextCorner, nudge, pan, pin, view, zoom } from "./state/moves.ts";
import {
  currentWorkbook,
  fitText,
  open,
  type Screen,
  setAxis,
  show,
  shownLaps,
  text,
  toggleLap,
  useStudio,
} from "./state/studio.ts";
import { chooseChannel } from "./tiles/channels.ts";
import { otherPanes, type TracesSettings } from "./tiles/traces.tsx";

export function go(screen: Screen) {
  useStudio.setState({ screen, editing: false });
}

export function openSheet(sheet: string) {
  useStudio.setState({ sheet, screen: "laps", selected: null });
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
    add({ id: "channel", text: words.tile.addChannel, key: "C" }, () => void addChannel());
    add({ id: "edit", text: words.view.edit, key: "E" }, () =>
      useStudio.setState({ editing: true, screen: "laps" }),
    );
    add({ id: "reference", text: `${words.laps.compareWith}…` }, () => void chooseReference());
  }
  for (const [id, name] of Object.entries(words.screens)) {
    add({ id: `go/${id}`, text: name }, () => go(id as Screen));
  }
  for (const sheet of currentWorkbook(state).sheets) {
    const hint = words.workbook.title;
    add({ id: `sheet/${sheet.id}`, text: sheet.name, hint }, () => openSheet(sheet.id));
  }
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

const typing = (target: EventTarget | null) =>
  target instanceof HTMLElement && target.closest("input, textarea, select") !== null;

/** Keys that work wherever people do not write. */
export function onKey(event: KeyboardEvent) {
  const command = event.ctrlKey || event.metaKey;
  if (command && event.key.toLowerCase() === "k") {
    event.preventDefault();
    void openPalette();
    return;
  }
  if (typing(event.target) || useStudio.getState().screen !== "laps") return;
  if (command && event.key.toLowerCase() === "z") {
    event.preventDefault();
    undo();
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
    "+": () => zoom(0.7),
    "=": () => zoom(0.7),
    "-": () => zoom(1 / 0.7),
    "[": () => nextCorner(-1),
    "]": () => nextCorner(1),
    f: fit,
    d: toggleAxis,
    c: () => void addChannel(),
    e: () => useStudio.setState(({ editing }) => ({ editing: !editing, selected: null })),
    Escape: () => {
      if (useStudio.getState().editing) useStudio.setState({ editing: false, selected: null });
      else pin(false);
    },
  };
  const { sheets } = currentWorkbook(useStudio.getState());
  const sheet = /^[1-9]$/.test(event.key) ? sheets[Number(event.key) - 1] : undefined;
  const action = sheet ? () => openSheet(sheet.id) : keys[event.key];
  if (!action) return;
  event.preventDefault();
  action();
}
