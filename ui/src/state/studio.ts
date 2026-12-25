import { create } from "zustand";
import { type Dictionary, dictionaries, type Language, systemLanguage } from "../i18n/index.ts";
import { Signal } from "../plot/signal.ts";
import { ask, listen, reasonOf } from "../service/client.ts";
import type {
  Catalog,
  ChannelInfo,
  DeviceInfo,
  Formula,
  Progress,
  Error as Reason,
  ReceiverInfo,
  Release,
  Request,
  SessionDetail,
  SessionInfo,
  Style,
  Track,
  Vehicle,
} from "../service/types.ts";
import { type Axis, bestLap, type LapRef, type ShownLap, sameLap } from "./laps.ts";
import { defaultWorkbook, type Workbook } from "./workbook.ts";

export type Screen = "library" | "laps" | "channels" | "maths" | "tracks" | "settings";

export interface Settings {
  theme: "system" | "dark" | "light";
  language: Language | null;
  /** Larger targets for fingers. */
  touch: boolean;
  /** Aerial images under the tracks. */
  satellite: boolean;
  /** Asks once a day whether there is a newer version. */
  updates: boolean;
  workbook: string;
}

export interface Studio {
  ready: boolean;
  sessions: Record<string, SessionInfo>;
  tracks: Record<string, Track>;
  vehicles: Vehicle[];
  formulas: Formula[];
  functions: [string, string][];
  catalog: Catalog;
  devices: DeviceInfo[];
  /** How devices send recordings here. Nothing if none can. */
  receiver: ReceiverInfo | null;
  /** A newer version of this program. */
  newer: Release | null;
  code: { name: string; code: string } | null;
  progress: { name: string; progress: Progress } | null;
  extensions: string[];
  /** Servers of images that there is a key for. */
  keys: string[];
  /** Nothing if a browser keeps the data. */
  folder: string | null;
  settings: Settings;
  /** Sessions that were opened, with all of their laps and channels. */
  details: Record<string, SessionDetail>;
  workbooks: Workbook[];

  screen: Screen;
  sheet: string;
  /** The one whose laps are listed. */
  session: string | null;
  /** The laps to look at, besides the reference. */
  laps: LapRef[];
  /** Nothing means the best lap of the session. */
  reference: LapRef | null;
  axis: Axis;
  editing: boolean;
  selected: string | null;
  maximized: string | null;
  showExtrema: boolean;
  sidebarOpen: boolean;
  shortcutsOpen: boolean;
  chord: string | null;
  palette: boolean;
  notice: { text: string; bad: boolean } | null;
  /** Just imported, and probably in the library twice now. */
  alike: string[];
}

const NO_CATALOG: Catalog = {
  channels: {},
  fields: {},
  devices: [],
  receiver: null,
  converters: [],
  imagery: [],
  worlds: {},
};
const SETTINGS: Settings = {
  theme: "system",
  language: null,
  touch: globalThis.matchMedia?.("(pointer: coarse)").matches ?? false,
  satellite: false,
  updates: true,
  workbook: "main",
};

export const useStudio = create<Studio>(() => ({
  ready: false,
  sessions: {},
  tracks: {},
  vehicles: [],
  formulas: [],
  functions: [],
  catalog: NO_CATALOG,
  devices: [],
  receiver: null,
  newer: null,
  code: null,
  progress: null,
  extensions: [],
  keys: [],
  folder: "",
  settings: SETTINGS,
  details: {},
  workbooks: [],
  screen: "library",
  sheet: "overview",
  session: null,
  laps: [],
  reference: null,
  axis: "distance",
  editing: false,
  selected: null,
  maximized: null,
  showExtrema: false,
  sidebarOpen: true,
  shortcutsOpen: false,
  chord: null,
  palette: false,
  notice: null,
  alike: [],
}));

const { getState: get, setState: set } = useStudio;

/** Where the cursor is, in metres or seconds from the beginning of the laps. */
export const cursor = new Signal<number | null>(null);
/** The part of the laps that plots show. Nothing is all of it. */
export const range = new Signal<readonly [number, number] | null>(null);
/** Counts what makes the lines on the screen out of date. */
export const revision = new Signal(0);

const byId = <T extends { id: string }>(items: T[]): Record<string, T> =>
  Object.fromEntries(items.map((it) => [it.id, it]));

/** Sessions as they arrive. Some loggers only know the time of day at the place,
 * and people were there: it is taken as one of this computer's zone. */
export function arrived(sessions: SessionInfo[]): Record<string, SessionInfo> {
  const real = (it: SessionInfo) => {
    if (!it.local_time) return it;
    const there = new Date(it.created * 1000);
    const [year, month, day] = [there.getUTCFullYear(), there.getUTCMonth(), there.getUTCDate()];
    const clock = [there.getUTCHours(), there.getUTCMinutes(), there.getUTCSeconds()] as const;
    return { ...it, created: new Date(year, month, day, ...clock).getTime() / 1000 };
  };
  return byId(sessions.map(real));
}

export function languageOf(state: Studio): Language {
  return state.settings.language ?? systemLanguage();
}

export function text(state: Studio = get()): Dictionary {
  return dictionaries[languageOf(state)];
}

export function useText(): Dictionary {
  return useStudio(text);
}

export function describe(reason: Reason): string {
  const { errors } = text();
  if (reason.kind === "device") return errors.device[reason.detail] ?? errors.device.protocol ?? "";
  if (reason.kind === "file" || reason.kind === "request") {
    return `${errors[reason.kind]}: ${reason.detail}`;
  }
  return errors[reason.kind];
}

/** The devices, and the addresses that somebody typed and that are still to pair. */
export function withTyped(devices: DeviceInfo[], before: DeviceInfo[]): DeviceInfo[] {
  const typed = before.filter(
    ({ name, address, known }) =>
      !known && name === address && !devices.some((it) => it.address === address),
  );
  return [...devices, ...typed];
}

let hideNotice = 0;

export function notify(message: string, bad = false) {
  set({ notice: { text: message, bad } });
  window.clearTimeout(hideNotice);
  hideNotice = window.setTimeout(() => set({ notice: null }), bad ? 8000 : 4000);
}

export function dismissNotice() {
  window.clearTimeout(hideNotice);
  set({ notice: null });
}

/** Tells people what went wrong, and gives nothing. */
export async function attempt<T>(work: Promise<T>): Promise<T | undefined> {
  try {
    return await work;
  } catch (error) {
    notify(describe(reasonOf(error)), true);
    return undefined;
  }
}

export async function start() {
  listen((event) => {
    switch (event.is) {
      case "sessions": {
        const open = get().details;
        set({ sessions: { ...get().sessions, ...arrived(event.sessions) } });
        // Their laps may be others now.
        if (event.sessions.some((it) => open[it.id])) renew();
        break;
      }
      case "tracks":
        set({ tracks: byId(event.tracks) });
        break;
      case "devices":
        set(({ devices }) => ({ devices: withTyped(event.devices, devices) }));
        break;
      case "code":
        set({ code: event });
        break;
      case "progress":
        set({ progress: event });
        break;
      case "receiver":
        set({ receiver: event.receiver });
        break;
    }
  });
  const begun = await ask({ do: "start" });
  const settings = { ...SETTINGS, ...(begun.settings as Partial<Settings> | null) };
  set({ settings });
  const saved = begun.workbooks as Workbook[];
  const workbooks = saved.length > 0 ? saved : [defaultWorkbook(text())];
  set({
    ready: true,
    sessions: arrived(begun.sessions),
    tracks: byId(begun.tracks),
    vehicles: begun.vehicles,
    formulas: begun.formulas,
    functions: begun.functions,
    catalog: begun.catalog,
    keys: begun.keys,
    devices: begun.devices,
    receiver: begun.receiver,
    extensions: begun.extensions,
    folder: begun.folder,
    workbooks,
    sheet: currentWorkbook({ ...get(), workbooks }).sheets[0]?.id ?? "",
  });
  if (settings.updates) void lookForUpdate();
}

/** Without a network, there is nothing to say. */
export async function lookForUpdate() {
  const newer = await ask({ do: "newer_version" }).catch(() => null);
  set({ newer });
}

const opening = new Map<string, Promise<SessionDetail>>();

function fetchDetail(session: string): Promise<SessionDetail> {
  const asked = opening.get(session);
  if (asked) return asked;
  const at = revision.get();
  const asking = ask({ do: "open", id: session }).then((detail) => {
    opening.delete(session);
    // Something changed meanwhile.
    if (at !== revision.get()) return fetchDetail(session);
    set({ details: { ...get().details, [session]: detail } });
    return detail;
  });
  opening.set(session, asking);
  asking.catch(() => opening.delete(session));
  return asking;
}

/** Gets the laps and channels of a session, once. */
export function load(session: string): Promise<SessionDetail> {
  const known = get().details[session];
  return known ? Promise.resolve(known) : fetchDetail(session);
}

/** Shows a session: its best lap, and the last one that was driven against it. */
export async function open(session: string) {
  set({ session, screen: "laps", laps: [], reference: null, maximized: null });
  const detail = await attempt(load(session));
  if (!detail || get().session !== session) return;
  const best = bestLap(detail);
  if (best === null) {
    show([{ session, lap: 0 }]);
    return;
  }
  const others = detail.laps.filter((it) => it.number !== best);
  // The second best one says more than an out lap.
  const next = others.sort((a, b) => a.end - a.start - (b.end - b.start))[0];
  show([{ session, lap: next?.number ?? best }]);
}

export function show(laps: LapRef[]) {
  // The laps of one track are as long as each other, so the view can stay.
  const whole = laps.some((it) => it.lap === 0);
  if (whole !== get().laps.some((it) => it.lap === 0)) {
    range.set(null);
    cursor.set(null);
  }
  set({ laps });
}

/** Adds a lap to the ones on the screen, or takes it away. */
export function toggleLap(lap: LapRef) {
  const { laps } = get();
  const rest = laps.filter((it) => !sameLap(it, lap) && it.lap !== 0);
  show(rest.length === laps.length ? [...rest, lap] : rest);
}

export function setAxis(axis: Axis) {
  if (axis === get().axis) return;
  range.set(null);
  cursor.set(null);
  set({ axis });
}

let shown: { from: unknown[]; laps: ShownLap[] } = { from: [], laps: [] };

/** The laps on the screen. The reference comes first. */
export function shownLaps(state: Studio): ShownLap[] {
  const { laps, reference, details, session } = state;
  const from = [
    laps,
    reference,
    session,
    session && details[session],
    ...laps.map((it) => details[it.session]),
  ];
  if (from.length === shown.from.length && from.every((it, index) => it === shown.from[index])) {
    return shown.laps;
  }
  const found: ShownLap[] = [];
  const whole = laps.some((it) => it.lap === 0);
  const best = session ? bestLap(details[session]) : null;
  const first = reference ?? (session && best ? { session, lap: best } : null);
  if (first && !whole && details[first.session]) found.push({ ...first, colour: 0 });
  for (const lap of laps) {
    if (!found.some((it) => sameLap(it, lap)) && details[lap.session]) {
      found.push({ ...lap, colour: found.length || 1 });
    }
  }
  shown = { from, laps: found };
  return found;
}

/** What all of what is on the screen is called. */
export function fitText(state: Studio): string {
  const words = text(state);
  return state.laps.some((it) => it.lap === 0) ? words.laps.whole : words.view.fit;
}

/** A whole session has no distance. */
export function shownAxis(state: Studio): Axis {
  const whole = state.laps.some((it) => it.lap === 0);
  const measured = shownLaps(state).every((it) => state.details[it.session]?.length != null);
  return whole || !measured ? "time" : state.axis;
}

export function lapOf(state: Studio, ref: LapRef) {
  return state.details[ref.session]?.laps.find((it) => it.number === ref.lap);
}

/** How far the longest lap on the screen goes along the axis. */
export function axisLength(state: Studio): number {
  const axis = shownAxis(state);
  let length = 0;
  for (const ref of shownLaps(state)) {
    const detail = state.details[ref.session];
    if (axis === "distance") length = Math.max(length, detail?.length ?? 0);
    else {
      const lap = lapOf(state, ref);
      length = Math.max(length, ref.lap === 0 ? (detail?.end ?? 0) : lap ? lap.end - lap.start : 0);
    }
  }
  return length;
}

export function findChannel(state: Studio, id: string): ChannelInfo | undefined {
  for (const ref of shownLaps(state)) {
    const found = state.details[ref.session]?.channels.find((it) => it.id === id);
    if (found) return found;
  }
  return undefined;
}

export function currentWorkbook(state: Studio): Workbook {
  const wanted = state.workbooks.find((it) => it.id === state.settings.workbook);
  return wanted ?? state.workbooks[0] ?? defaultWorkbook(text(state));
}

/** After a change that makes other values out of the same recordings. What is
 * on the screen stays there until the new one comes. */
export function renew() {
  revision.set(revision.get() + 1);
  const { session, laps, reference, sessions, details } = get();
  const needed = [session, reference?.session, ...laps.map((it) => it.session)];
  const kept: Record<string, SessionDetail> = {};
  for (const id of new Set(needed)) {
    const detail = id && details[id];
    if (detail) kept[id] = detail;
    if (id && sessions[id]) void attempt(fetchDetail(id));
  }
  set({ details: kept });
}

/** Sends a change to the service, and gets open sessions again if they depend
 * on it. */
async function save(request: Request, affects: boolean) {
  const done = await attempt(ask(request).then(() => true));
  if (done && affects) renew();
  return done ?? false;
}

export function saveSettings(change: Partial<Settings>) {
  const settings = { ...get().settings, ...change };
  set({ settings });
  void save({ do: "save_settings", settings }, false);
}

const waiting = new Map<string, number>();

/** Changes a workbook. It is written once people stop changing it. */
export function saveWorkbook(workbook: Workbook) {
  const { workbooks } = get();
  const known = workbooks.some((it) => it.id === workbook.id);
  set({
    workbooks: known
      ? workbooks.map((it) => (it.id === workbook.id ? workbook : it))
      : [...workbooks, workbook],
  });
  window.clearTimeout(waiting.get(workbook.id));
  const write = () => {
    waiting.delete(workbook.id);
    void save({ do: "save_workbook", id: workbook.id, workbook }, false);
  };
  waiting.set(workbook.id, window.setTimeout(write, 500));
}

export function deleteWorkbook(id: string) {
  window.clearTimeout(waiting.get(id));
  const rest = get().workbooks.filter((it) => it.id !== id);
  set({ workbooks: rest.length > 0 ? rest : [defaultWorkbook(text())] });
  set({ sheet: currentWorkbook(get()).sheets[0]?.id ?? "" });
  void save({ do: "delete_workbook", id }, false);
}

export function saveFormulas(formulas: Formula[]) {
  set({ formulas });
  return save({ do: "save_maths", formulas }, true);
}

export function saveTrack(track: Track) {
  set({ tracks: { ...get().tracks, [track.id]: track } });
  return save({ do: "save_track", track }, true);
}

export function moveFinish(id: string, metres: number) {
  return save({ do: "move_finish", id, metres }, true);
}

export function deleteTrack(id: string) {
  return save({ do: "delete_track", id }, true);
}

export function saveVehicle(vehicle: Vehicle) {
  const rest = get().vehicles.filter((it) => it.id !== vehicle.id);
  set({ vehicles: [...rest, vehicle].sort((a, b) => a.name.localeCompare(b.name)) });
  return save({ do: "save_vehicle", vehicle }, true);
}

export function deleteVehicle(id: string) {
  set({ vehicles: get().vehicles.filter((it) => it.id !== id) });
  return save({ do: "delete_vehicle", id }, true);
}

export function saveStyle(id: string, style: Style) {
  const { catalog } = get();
  const channels = { ...catalog.channels, [id]: { ...catalog.channels[id], ...style } };
  const units = catalog.channels[id]?.unit !== style.unit;
  set({ catalog: { ...catalog, channels } });
  return save({ do: "save_style", id, style }, units);
}

export function saveSession(session: SessionInfo) {
  const before = get().sessions[session.id];
  set({ sessions: { ...get().sessions, [session.id]: session } });
  const { id, name, notes, vehicle } = session;
  return save({ do: "save_session", id, name, notes, vehicle }, before?.vehicle !== vehicle);
}

export async function deleteSessions(ids: string[]) {
  if (!(await save({ do: "delete_sessions", ids }, false))) return;
  const sessions = { ...get().sessions };
  const details = { ...get().details };
  for (const id of ids) {
    delete sessions[id];
    delete details[id];
  }
  const gone = (id: string | null | undefined) => id != null && ids.includes(id);
  const { session, laps, reference } = get();
  set({
    sessions,
    details,
    session: gone(session) ? null : session,
    maximized: gone(session) ? null : get().maximized,
    laps: laps.filter((it) => !gone(it.session)),
    reference: gone(reference?.session) ? null : reference,
  });
}

/** Copies files into the library, and opens the session if there is only one. */
export async function importFiles(paths: string[]) {
  if (paths.length === 0) return;
  const done = await attempt(ask({ do: "import", paths }));
  if (!done) return;
  const words = text().library;
  const why = done.failed.map(([name, error]) => `${name}: ${describe(error)}`);
  const more = why.length > 4 ? [`+ ${why.splice(3).length}`] : [];
  if (why.length > 0) notify([...why, ...more].join("\n"), true);
  else if (done.added.length === 0) notify(words.known);
  // These stay in view, for people to say which ones to keep.
  set({ alike: done.alike });
  if (done.alike.length > 0) return;
  const only = [...done.added, ...done.known];
  if (only.length === 1 && only[0]) void open(only[0]);
}
