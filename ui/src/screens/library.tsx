import { useCallback, useEffect, useMemo, useState } from "react";
import { hasOverlay, typing } from "../commands.ts";
import { bytes, kilometres, lapTime, number } from "../i18n/format.ts";
import { askSure } from "../parts/ask.tsx";
import { choose } from "../parts/chooser.tsx";
import { Field, TextInput } from "../parts/fields.tsx";
import { Icon } from "../parts/icons.tsx";
import { Dialog, openMenu } from "../parts/menu.tsx";
import { ahead } from "../service/ahead.ts";
import { ask, browse, onDrop, pick, reasonOf, saveAs } from "../service/client.ts";
import type { DeviceInfo, RemoteInfo, SessionInfo } from "../service/types.ts";
import { record } from "../state/laps.ts";
import {
  attempt,
  deleteSessions,
  describe,
  importFiles,
  notify,
  open,
  saveSession,
  text,
  useStudio,
  useText,
} from "../state/studio.ts";
import { useLook } from "../tiles/hooks.ts";
import { clockText, dayText, trackName } from "./names.ts";
import { ReceiverCard } from "./receiver.tsx";

declare const __REPOSITORY__: string;

/* The list. */

interface Filter {
  track: string | null;
  vehicle: string | null;
  year: string | null;
  words: string;
}

const NO_FILTER: Filter = { track: null, vehicle: null, year: null, words: "" };
const yearOf = (it: SessionInfo) => String(new Date(it.created * 1000).getFullYear());

/** Sessions on the same track on the same day are one group, the newest first. */
export function groupSessions(sessions: SessionInfo[]): SessionInfo[][] {
  const groups = new Map<string, SessionInfo[]>();
  for (const it of [...sessions].sort((a, b) => a.created - b.created)) {
    const key = `${new Date(it.created * 1000).toDateString()}/${it.track}`;
    const group = groups.get(key);
    if (group) group.push(it);
    else groups.set(key, [it]);
  }
  return [...groups.values()].reverse();
}

function LapBars({ laps }: { laps: number[] }) {
  const best = Math.min(...laps);
  const worst = Math.max(...laps);
  const span = Math.max(1, worst - best);
  // An out lap would make all others look the same.
  const limit = Math.min(span, best * 0.12);
  return (
    <span className="bars">
      {laps.slice(0, 40).map((it, index) => (
        <i
          // biome-ignore lint/suspicious/noArrayIndexKey: laps are their numbers
          key={index}
          className={it === best ? "best" : undefined}
          style={{ height: 6 + 14 * Math.min(1, (it - best) / limit) }}
        />
      ))}
    </span>
  );
}

function EditSession({ session, onClose }: { session: SessionInfo; onClose: () => void }) {
  const words = useText();
  const vehicles = useStudio((state) => state.vehicles);
  const [name, setName] = useState(session.name);
  const [notes, setNotes] = useState(session.notes);
  const [vehicle, setVehicle] = useState(session.vehicle ?? "");
  const save = () => {
    onClose();
    void saveSession({ ...session, name: name.trim(), notes, vehicle: vehicle || null });
  };
  return (
    <Dialog title={words.common.session} onClose={onClose}>
      <Field label={words.common.name}>
        <input
          className="input"
          value={name}
          placeholder={trackName(session.track)}
          onChange={(event) => setName(event.target.value)}
          onKeyDown={(event) => event.key === "Enter" && save()}
        />
      </Field>
      <Field label={words.library.vehicle}>
        <select
          className="input"
          value={vehicle}
          onChange={(event) => setVehicle(event.target.value)}
        >
          <option value="">{words.common.none}</option>
          {vehicles.map((it) => (
            <option key={it.id} value={it.id}>
              {it.name}
            </option>
          ))}
        </select>
      </Field>
      <Field label={words.library.notes}>
        <textarea
          className="input"
          rows={4}
          value={notes}
          onChange={(event) => setNotes(event.target.value)}
        />
      </Field>
      <div className="row end">
        <button type="button" className="button" onClick={onClose}>
          {words.common.cancel}
        </button>
        <button type="button" className="button main" onClick={save}>
          {words.common.save}
        </button>
      </div>
    </Dialog>
  );
}

async function exportSessions(ids: string[]) {
  const path = await saveAs(ids.length === 1 ? `${ids[0]}.zip` : "sessions.zip");
  if (path) await attempt(ask({ do: "export_sessions", ids, path }));
}

/** A replay has everybody who was there. */
async function addCar({ id, cars, car }: SessionInfo) {
  const choices = cars
    .map((it, index) => ({ id: String(index), text: it }))
    .filter((_, index) => index !== car);
  const chosen = await choose(text().library.addCar, choices);
  if (chosen === null) return;
  const added = await attempt(ask({ do: "add_car", id, car: Number(chosen) }));
  if (added) notify(text().common.done);
}

function Group({
  sessions,
  marked,
  focusedId,
  mark,
  edit,
}: {
  sessions: SessionInfo[];
  marked: Set<string>;
  focusedId: string | null;
  mark: (id: string, more: boolean) => void;
  edit: (session: SessionInfo) => void;
}) {
  const words = useText();
  const speed = useLook("speed");
  const first = sessions[0];
  const fastest = record(sessions);
  if (!first) return null;
  const menu = (at: Parameters<typeof openMenu>[0], session: SessionInfo) => {
    const ids = marked.has(session.id) ? [...marked] : [session.id];
    const remove = async () => {
      const { library, common } = text();
      if (await askSure(library.delete, library.deleteAsk, common.delete))
        await deleteSessions(ids);
    };
    const others = session.cars.length > 1 && ids.length === 1;
    openMenu(at, [
      { text: words.workbook.rename, off: ids.length > 1, do: () => edit(session) },
      ...(others ? [{ text: `${words.library.addCar}…`, do: () => void addCar(session) }] : []),
      { text: words.library.export, do: () => void exportSessions(ids) },
      "line",
      { text: words.common.delete, colour: "var(--bad)", do: () => void remove() },
    ]);
  };
  return (
    <section className="group">
      <header>
        <h2>{trackName(first.track)}</h2>
        <span className="quiet">{dayText(first.created)}</span>
      </header>
      <table>
        <thead>
          <tr>
            <th>{words.library.start}</th>
            <th>{words.common.laps}</th>
            <th>{words.library.best}</th>
            <th className="left">{words.library.lapTimes}</th>
            <th>{words.library.topSpeed}</th>
            <th>{words.library.distance}</th>
            <th>{words.library.duration}</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {sessions.map((it) => {
            const best = it.laps.length > 0 ? Math.min(...it.laps) : null;
            return (
              <tr
                key={it.id}
                data-session={it.id}
                data-focused={focusedId === it.id || undefined}
                aria-selected={marked.has(it.id)}
                onPointerEnter={() => ahead.session(it.id)}
                onClick={(event) => {
                  if (event.ctrlKey || event.metaKey) mark(it.id, true);
                  else void open(it.id);
                }}
                onContextMenu={(event) => {
                  event.preventDefault();
                  menu(event, it);
                }}
              >
                <td>
                  <span className="name">
                    <b className="figure">{clockText(it.created)}</b>
                    <span>{it.name}</span>
                    {it.simulated && <span className="tag">{words.library.simulated}</span>}
                    <span className="quiet">{it.notes.split("\n")[0]?.slice(0, 60)}</span>
                  </span>
                </td>
                <td className="figure">{it.laps.length || "–"}</td>
                <td
                  className="figure"
                  style={
                    best !== null && best === fastest && !it.simulated
                      ? { color: "var(--lap-0)" }
                      : undefined
                  }
                >
                  {lapTime(best)}
                </td>
                <td className="left">{it.laps.length > 0 && <LapBars laps={it.laps} />}</td>
                <td className="figure">
                  {number(it.top_speed, 0)} <span className="quiet">{speed.unit}</span>
                </td>
                <td className="figure">{kilometres(it.distance)}</td>
                <td className="figure">{lapTime(it.duration, 0)}</td>
                <td>
                  <button
                    type="button"
                    className="button plain"
                    aria-label={words.palette.open}
                    onClick={(event) => {
                      event.stopPropagation();
                      menu(event.currentTarget, it);
                    }}
                  >
                    <Icon name="more" size={16} />
                  </button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}

function Chips({
  title,
  options,
  value,
  onChange,
}: {
  title: string;
  options: [string, string][];
  value: string | null;
  onChange: (value: string | null) => void;
}) {
  const words = useText();
  if (options.length < 2) return null;
  return (
    <>
      <span className="label">{title}</span>
      <div className="chips">
        <button type="button" aria-pressed={value === null} onClick={() => onChange(null)}>
          {words.library.all}
        </button>
        {options.map(([id, name]) => (
          <button
            key={id}
            type="button"
            aria-pressed={value === id}
            onClick={() => onChange(value === id ? null : id)}
          >
            {name}
          </button>
        ))}
      </div>
    </>
  );
}

function Filters({
  sessions,
  filter,
  onChange,
}: {
  sessions: SessionInfo[];
  filter: Filter;
  onChange: (filter: Filter) => void;
}) {
  const words = useText();
  const vehicles = useStudio((state) => state.vehicles);
  const tracks = [...new Set(sessions.flatMap((it) => it.track ?? []))];
  const used = vehicles.filter((it) => sessions.some((session) => session.vehicle === it.id));
  const years = [...new Set(sessions.map(yearOf))].sort().reverse();
  return (
    <aside className="panel">
      <div>
        <h2>{words.screens.library}</h2>
        <p className="quiet">
          {sessions.length} ·{" "}
          {kilometres(sessions.reduce((sum, it) => sum + (it.distance ?? 0), 0))}
        </p>
      </div>
      <div className="search-box">
        <input
          className="input"
          type="search"
          data-search="true"
          placeholder={words.common.search}
          aria-label={words.common.search}
          value={filter.words}
          onChange={(event) => onChange({ ...filter, words: event.target.value })}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.stopPropagation();
              if (filter.words) onChange({ ...filter, words: "" });
              else event.currentTarget.blur();
            }
          }}
        />
        {!filter.words && <kbd className="search-kbd">/</kbd>}
      </div>
      <Chips
        title={words.library.track}
        options={tracks.map((it) => [it, trackName(it)])}
        value={filter.track}
        onChange={(track) => onChange({ ...filter, track })}
      />
      <Chips
        title={words.library.vehicle}
        options={used.map((it) => [it.id, it.name])}
        value={filter.vehicle}
        onChange={(vehicle) => onChange({ ...filter, vehicle })}
      />
      <Chips
        title={words.library.year}
        options={years.map((it) => [it, it])}
        value={filter.year}
        onChange={(year) => onChange({ ...filter, year })}
      />
    </aside>
  );
}

/* Devices. */

function DeviceCard({ device }: { device: DeviceInfo }) {
  const words = useText();
  const code = useStudio((state) => (state.code?.name === device.name ? state.code.code : null));
  const progress = useStudio((state) =>
    state.progress?.name === device.name ? state.progress.progress : null,
  );
  const [recordings, setRecordings] = useState<RemoteInfo[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const { name, known, near } = device;

  const work = async (what: () => Promise<unknown>, mayBeAway = false) => {
    setBusy(true);
    setProblem(null);
    try {
      await what();
    } catch (error) {
      const reason = reasonOf(error);
      const away = reason.kind === "device" && reason.detail === "unreachable";
      if (!(away && mayBeAway)) setProblem(describe(reason));
    }
    setBusy(false);
    useStudio.setState({ code: null, progress: null });
  };
  const look = async () => setRecordings(await ask({ do: "list_recordings", name }));
  // One that does not announce itself may still answer.
  // biome-ignore lint/correctness/useExhaustiveDependencies: when it comes or goes
  useEffect(() => {
    if (!near) setRecordings(null);
    if (known) void work(look, !near);
  }, [known, near]);

  const fresh = (recordings ?? []).filter((it) => it.missing > 0);
  const copy = (ids: string[]) =>
    work(async () => {
      await ask({ do: "copy_recordings", name, ids });
      await look();
    });
  const size = fresh.reduce((sum, it) => sum + it.missing, 0);
  return (
    <div className="card">
      <div className="row">
        <div className="grow" style={{ minWidth: 0 }}>
          <h3>{name}</h3>
          <span className="quiet">
            {near || recordings ? words.devices.here : words.devices.far}
          </span>
        </div>
        {known && (
          <button
            type="button"
            className="button plain"
            aria-label={words.devices.forget}
            onClick={(event) =>
              openMenu(event.currentTarget, [
                ...(recordings ?? []).slice(0, 30).map((it) => ({
                  text: `${dayText(it.created)} ${clockText(it.created)} · ${lapTime(it.best)}`,
                  key: [
                    it.active ? words.devices.recording : "",
                    it.missing > 0 ? bytes(it.missing) : words.devices.copied,
                  ]
                    .filter(Boolean)
                    .join(" · "),
                  off: busy || it.missing === 0,
                  do: () => void copy([it.id]),
                })),
                "line",
                {
                  text: words.devices.forget,
                  do: () => void attempt(ask({ do: "forget_device", name })),
                },
              ])
            }
          >
            <Icon name="more" size={16} />
          </button>
        )}
      </div>
      {code && (
        <>
          <div className="code">{`${code.slice(0, 3)} ${code.slice(3)}`}</div>
          <p className="quiet">{words.devices.code}</p>
        </>
      )}
      {progress && (
        <>
          <div className="progress">
            <i style={{ width: `${(progress.done / Math.max(1, progress.total)) * 100}%` }} />
          </div>
          <div className="row">
            <span className="grow figure">
              {bytes(progress.done)} / {bytes(progress.total)}
            </span>
            <button
              type="button"
              className="button plain"
              onClick={() => void ask({ do: "stop_copy" })}
            >
              {words.devices.stop}
            </button>
          </div>
        </>
      )}
      {problem && <p className="bad">{problem}</p>}
      {!known && !code && (
        <>
          {!problem && <p className="quiet">{words.devices.pairHint}</p>}
          <button
            type="button"
            className="button main"
            disabled={busy}
            onClick={() => {
              const { address, protocol } = device;
              void work(() => ask({ do: "pair_device", name, address, protocol }));
            }}
          >
            {words.devices.pair}
          </button>
        </>
      )}
      {known && recordings && !progress && fresh.length === 0 && (
        <span className="quiet">{words.devices.upToDate}</span>
      )}
      {known && fresh.length > 0 && !progress && (
        <button
          type="button"
          className="button main"
          disabled={busy}
          onClick={() => void copy(fresh.map((it) => it.id))}
        >
          {words.devices.copyNew} · {fresh.length} · {bytes(size)}
        </button>
      )}
    </div>
  );
}

function Devices() {
  const words = useText();
  const devices = useStudio((state) => state.devices);
  const kinds = useStudio((state) => state.catalog.devices);
  useEffect(() => {
    void ask({ do: "watch_devices", on: true }).catch(() => {});
    return () => void ask({ do: "watch_devices", on: false }).catch(() => {});
  }, []);
  const addAddress = (address: string) => {
    const kind = kinds[0];
    if (!kind || !address.trim()) return;
    const place = address.includes(":") ? address.trim() : `${address.trim()}:${kind.port}`;
    const device = {
      name: place,
      address: place,
      protocol: kind.protocol,
      known: false,
      near: true,
    };
    const rest = devices.filter((it) => it.name !== place);
    useStudio.setState({ devices: [...rest, device] });
  };
  return (
    <>
      <span className="label">{words.devices.title}</span>
      {devices.map((it) => (
        <DeviceCard key={it.name} device={it} />
      ))}
      {devices.length === 0 && <p className="quiet">{words.devices.none}</p>}
      <TextInput value="" placeholder={words.devices.address} onCommit={addAddress} />
      <ReceiverCard />
    </>
  );
}

function Sources() {
  const words = useText();
  const inBrowser = useStudio((state) => state.folder === null);
  const extensions = useStudio((state) => state.extensions);
  const choose = async (folder: boolean) =>
    importFiles(await pick(folder ? { folder } : { extensions }));
  return (
    <aside className="panel">
      {!inBrowser && <Devices />}
      <span className="label">{words.library.import}</span>
      <div className="dropzone">
        <span>{words.library.drop}</span>
        <button type="button" className="button" onClick={() => void choose(false)}>
          {words.library.choose}
        </button>
        <button type="button" className="button" onClick={() => void choose(true)}>
          {words.library.chooseFolder}
        </button>
      </div>
      {inBrowser && (
        <>
          <p className="quiet">{words.browser.app}</p>
          <button
            type="button"
            className="button"
            onClick={() => void attempt(browse(`${__REPOSITORY__}/releases`))}
          >
            {words.browser.getApp}
          </button>
        </>
      )}
    </aside>
  );
}

export function LibraryScreen() {
  const words = useText();
  const byId = useStudio((state) => state.sessions);
  const tracks = useStudio((state) => state.tracks);
  const extensions = useStudio((state) => state.extensions);
  const [filter, setFilter] = useState(NO_FILTER);
  const [marked, setMarked] = useState<Set<string>>(new Set());
  const alike = useStudio((state) => state.alike);
  const [focusedId, setFocusedId] = useState<string | null>(null);
  const [edited, setEdited] = useState<SessionInfo | null>(null);
  const [over, setOver] = useState(false);
  const inBrowser = useStudio((state) => state.folder === null);

  useEffect(
    () =>
      onDrop(({ over, paths }) => {
        setOver(over);
        if (paths) void importFiles(paths);
      }),
    [],
  );

  useEffect(() => {
    if (alike.length > 0) setMarked(new Set(alike));
  }, [alike]);
  const twice = marked.size > 0 && [...marked].every((it) => alike.includes(it));

  const sessions = useMemo(() => Object.values(byId), [byId]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: names of tracks can be searched
  const groups = useMemo(() => {
    const wanted = filter.words.toLowerCase().split(/\s+/).filter(Boolean);
    const fits = (it: SessionInfo) => {
      const text = `${it.name} ${it.notes} ${trackName(it.track)}`.toLowerCase();
      return (
        (!filter.track || it.track === filter.track) &&
        (!filter.vehicle || it.vehicle === filter.vehicle) &&
        (!filter.year || yearOf(it) === filter.year) &&
        wanted.every((word) => text.includes(word))
      );
    };
    return groupSessions(sessions.filter(fits));
  }, [sessions, filter, tracks]);

  const flatIds = useMemo(() => groups.flat().map((it) => it.id), [groups]);

  const mark = useCallback(
    (id: string) =>
      setMarked((before) => {
        const next = new Set(before);
        if (!next.delete(id)) next.add(id);
        return next;
      }),
    [],
  );

  const filtered = Boolean(filter.track || filter.vehicle || filter.year || filter.words);

  useEffect(() => {
    const onLibraryKey = (event: KeyboardEvent) => {
      if (hasOverlay() || typing(event.target) || event.ctrlKey || event.metaKey || event.altKey) {
        return;
      }
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        if (flatIds.length === 0) return;
        event.preventDefault();
        const at = focusedId ? flatIds.indexOf(focusedId) : -1;
        const next =
          event.key === "ArrowDown"
            ? (flatIds[at + 1] ?? flatIds[0])
            : (flatIds[at - 1] ?? flatIds.at(-1));
        if (!next) return;
        setFocusedId(next);
        document
          .querySelector<HTMLElement>(`[data-session="${next}"]`)
          ?.scrollIntoView({ block: "nearest" });
        return;
      }
      if (event.key === "Enter" && focusedId && flatIds.includes(focusedId)) {
        event.preventDefault();
        void open(focusedId);
        return;
      }
      if (event.key === " " && focusedId && flatIds.includes(focusedId)) {
        event.preventDefault();
        mark(focusedId);
        return;
      }
      if (event.key === "Escape") {
        if (marked.size > 0) setMarked(new Set());
        else if (filtered) setFilter(NO_FILTER);
        else setFocusedId(null);
        return;
      }
      if (event.key.toLowerCase() === "i") {
        event.preventDefault();
        void pick({ extensions }).then((paths) => importFiles(paths));
      }
    };
    window.addEventListener("keydown", onLibraryKey);
    return () => window.removeEventListener("keydown", onLibraryKey);
  }, [flatIds, focusedId, marked.size, filtered, extensions, mark]);

  const removeMarked = async () => {
    const ids = [...marked];
    if (ids.length === 0) return;
    const { library, common } = text();
    if (await askSure(library.delete, library.deleteAsk, common.delete)) {
      await deleteSessions(ids);
      setMarked(new Set());
    }
  };
  const example = async () => {
    const id = await attempt(ask({ do: "add_example" }));
    if (id) notify(words.common.done);
  };
  return (
    <div className={over ? "library dropping" : "library"}>
      <Filters sessions={sessions} filter={filter} onChange={setFilter} />
      <div className="groups">
        {marked.size > 0 && (
          <div className="selection-bar">
            <span className="grow">
              <b className="figure">{marked.size}</b>{" "}
              {twice ? words.library.alike : words.library.selected}
            </span>
            <button
              type="button"
              className="button"
              onClick={() => void exportSessions([...marked])}
            >
              {words.library.export}
            </button>
            <button type="button" className="button bad" onClick={() => void removeMarked()}>
              {words.common.delete}
            </button>
            <button type="button" className="button plain" onClick={() => setMarked(new Set())}>
              {words.common.clear}
            </button>
          </div>
        )}
        {groups.map((it) => (
          <Group
            key={it[0]?.id}
            sessions={it}
            marked={marked}
            focusedId={focusedId}
            mark={mark}
            edit={setEdited}
          />
        ))}
        {sessions.length > 0 && groups.length === 0 && (
          <div className="empty">
            <span>{words.palette.nothing}</span>
            <button type="button" className="button" onClick={() => setFilter(NO_FILTER)}>
              {words.common.reset}
            </button>
          </div>
        )}
        {sessions.length === 0 && (
          <div className="empty">
            <h2>{words.library.empty}</h2>
            <span>{inBrowser ? words.browser.empty : words.library.emptyHint}</span>
            <button type="button" className="button main" onClick={() => void example()}>
              {words.library.example}
            </button>
          </div>
        )}
      </div>
      <Sources />
      {edited && <EditSession session={edited} onClose={() => setEdited(null)} />}
    </div>
  );
}
