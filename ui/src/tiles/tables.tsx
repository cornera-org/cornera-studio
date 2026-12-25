import { useEffect, useState } from "react";
import { lapTime, number, signed } from "../i18n/format.ts";
import { Field, Switch, TextInput } from "../parts/fields.tsx";
import { Icon } from "../parts/icons.tsx";
import { openMenu } from "../parts/menu.tsx";
import { lapColour } from "../plot/colours.ts";
import type { CornerReport, Request, Stats } from "../service/types.ts";
import { bestLap, duration, lapKey, type ShownLap, theoreticalBest } from "../state/laps.ts";
import { showPart } from "../state/moves.ts";
import { lapOf, range, saveSession, toggleLap, useStudio, useText } from "../state/studio.ts";
import { chooseChannel } from "./channels.ts";
import { useAnswer, useAnswers, useAxis, useLaps, useLook, useLooks, usePair } from "./hooks.ts";
import { kind, type TileProps } from "./kinds.ts";

const colourOf = (lap: ShownLap) => ({ color: `var(--${lapColour(lap.colour)})` });

function Difference({ value, decimals = 3 }: { value: number | null; decimals?: number }) {
  const digits = signed(value, decimals);
  const none = value === null || Number(digits.replace(/[+−]/, "")) === 0;
  return <span className={none ? "figure" : `figure ${value > 0 ? "bad" : "good"}`}>{digits}</span>;
}

function Waiting({ text }: { text: string }) {
  return (
    <div className="empty">
      <span>{text}</span>
    </div>
  );
}

/* Sectors. */

function Sectors() {
  const words = useText();
  const laps = useLaps();
  const { own, reference } = usePair();
  const details = useStudio((state) => state.details);
  const track = own && details[own.session]?.track;
  const found = laps.map((it) => lapOf(useStudio.getState(), it));
  // Nobody can drive one sector in a game and the next one on the track.
  const sessions = useStudio((state) => state.sessions);
  const game = own && sessions[own.session]?.simulated;
  const same = laps.filter((it) => sessions[it.session]?.simulated === game);
  const ideal = theoreticalBest([...new Set(same.map((it) => details[it.session]))]);
  if (!track || !found[0]?.sectors.length) return <Waiting text={words.tile.trackMissing} />;
  const main = own ? laps.indexOf(own) : 0;
  const base = reference ? laps.indexOf(reference) : -1;
  const ends = [0, ...track.sectors, details[own.session]?.length ?? 0];
  const rows = ideal.sectors.map((best, index) => ({
    best,
    from: ends[index] ?? 0,
    to: ends[index + 1] ?? 0,
    times: found.map((it) => it?.sectors[index] ?? null),
  }));
  const lost = (times: (number | null)[]) => {
    const [mine, theirs] = [times[main], times[base]];
    return mine != null && theirs != null ? mine - theirs : null;
  };
  const totals = found.map((it) => (it ? duration(it) : null));
  return (
    <div className="scroll">
      <table>
        <thead>
          <tr>
            <th>{words.tile.sector}</th>
            {laps.map((lap) => (
              <th key={lapKey(lap)}>
                {words.common.lap} {lap.lap}
              </th>
            ))}
            {base >= 0 && <th>{words.tile.difference}</th>}
          </tr>
        </thead>
        <tbody>
          {rows.map((row, index) => (
            // biome-ignore lint/suspicious/noArrayIndexKey: sectors are their numbers
            <tr key={index} className="clickable" onClick={() => showPart(row.from, row.to)}>
              <td>S{index + 1}</td>
              {row.times.map((time, lap) => {
                const shown = laps[lap] as ShownLap;
                return (
                  <td key={lapKey(shown)} className="figure" style={colourOf(shown)}>
                    {lapTime(time)}
                  </td>
                );
              })}
              {base >= 0 && (
                <td>
                  <Difference value={lost(row.times)} />
                </td>
              )}
            </tr>
          ))}
          <tr>
            <td>{words.common.lap}</td>
            {totals.map((time, lap) => {
              const shown = laps[lap] as ShownLap;
              return (
                <td key={lapKey(shown)} className="figure" style={colourOf(shown)}>
                  <b>{lapTime(time)}</b>
                </td>
              );
            })}
            {base >= 0 && (
              <td>
                <Difference value={lost(totals)} />
              </td>
            )}
          </tr>
          <tr>
            <td>{words.laps.theoretical}</td>
            <td className="figure" colSpan={laps.length}>
              {lapTime(ideal.total)}
            </td>
            {base >= 0 && <td />}
          </tr>
        </tbody>
      </table>
    </div>
  );
}

export const sectors = kind({ icon: "sectors", settings: {}, View: Sectors });

/* Every lap of the session. */

function LapTimes() {
  const words = useText();
  const session = useStudio((state) => state.session);
  const detail = useStudio((state) => (session ? state.details[session] : undefined));
  const laps = useLaps();
  if (!session || !detail) return null;
  if (detail.laps.length === 0) {
    return (
      <div className="empty">
        <span>{words.tile.noLaps}</span>
      </div>
    );
  }
  const best = bestLap(detail);
  const bestTime = detail.laps.find((it) => it.number === best);
  const ideal = theoreticalBest([detail]);
  return (
    <div className="scroll">
      <table>
        <thead>
          <tr>
            <th>{words.common.lap}</th>
            <th>{words.tile.time}</th>
            <th>{words.tile.difference}</th>
            {ideal.sectors.map((_, index) => (
              // biome-ignore lint/suspicious/noArrayIndexKey: sectors are their numbers
              <th key={index}>S{index + 1}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {detail.laps.map((lap) => {
            const shown = laps.find((it) => it.session === session && it.lap === lap.number);
            const style = shown && colourOf(shown);
            const off = bestTime ? duration(lap) - duration(bestTime) : null;
            return (
              <tr
                key={lap.number}
                className="clickable"
                aria-selected={shown !== undefined}
                onClick={() => toggleLap({ session, lap: lap.number })}
              >
                <td className="figure" style={style}>
                  {lap.number}
                </td>
                <td className="figure" style={style}>
                  {lapTime(duration(lap))}
                </td>
                <td className="figure quiet">
                  {lap.number === best ? words.laps.best : signed(off, 2)}
                </td>
                {lap.sectors.map((time, index) => (
                  <td
                    // biome-ignore lint/suspicious/noArrayIndexKey: sectors are their numbers
                    key={index}
                    className="figure"
                    style={time === ideal.sectors[index] ? { color: "var(--lap-0)" } : undefined}
                  >
                    {lapTime(time)}
                  </td>
                ))}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

export const laps = kind({ icon: "laps", settings: {}, View: LapTimes });

/* Corner by corner. */

function useCorners(): CornerReport[] | null {
  const { own, reference } = usePair();
  const axis = useAxis();
  return useAnswer(
    own && reference && axis === "distance"
      ? {
          do: "corners" as const,
          id: own.session,
          lap: own.lap,
          other: reference.session,
          reference: reference.lap,
        }
      : null,
  );
}

function Corners() {
  const words = useText();
  const report = useCorners();
  const speed = useLook("speed");
  if (!report) return <Waiting text={words.tile.twoLaps} />;
  const sorted = [...report].sort((a, b) => b.lost - a.lost);
  const worst = Math.max(0.05, ...sorted.map((it) => Math.abs(it.lost)));
  const braking = (early: number | null) => {
    if (early === null) return "–";
    const metres = Math.round(Math.abs(early));
    if (metres < 2) return words.tile.same;
    return `${metres} m ${early > 0 ? words.tile.early : words.tile.late}`;
  };
  return (
    <div className="scroll">
      <table>
        <thead>
          <tr>
            <th>{words.tile.corner}</th>
            <th className="left">{words.tile.time}</th>
            <th>{words.tile.braking}</th>
            <th>
              {words.tile.apexSpeed} {speed.unit}
            </th>
            <th className="left">{words.tile.cause}</th>
          </tr>
        </thead>
        <tbody>
          {sorted.map((it) => (
            <tr key={it.name} className="clickable" onClick={() => showPart(it.from, it.to)}>
              <td>
                <b>{it.name}</b>
              </td>
              <td className={it.lost > 0 ? "left bad" : "left good"}>
                <i className="lossbar" style={{ width: (Math.abs(it.lost) / worst) * 80 }} />
                <Difference value={it.lost} decimals={2} />
              </td>
              <td className="figure">{braking(it.brakes_early)}</td>
              <td className="figure">
                {number(it.speed, 0)} ({signed(it.speed - it.reference_speed, 0)})
              </td>
              <td className="left quiet">{words.causes[it.cause]}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export const corners = kind({ icon: "corners", settings: {}, View: Corners });

function Summary() {
  const words = useText();
  const report = useCorners();
  const { own, reference } = usePair();
  const times = useStudio((state) => {
    const [mine, theirs] = [own && lapOf(state, own), reference && lapOf(state, reference)];
    return mine && theirs ? `${duration(mine)} ${duration(theirs)}` : "";
  });
  const [mine, theirs] = times.split(" ").map(Number);
  if (!own || !reference || mine === undefined || theirs === undefined) {
    return <Waiting text={words.tile.twoLaps} />;
  }
  const lost = mine - theirs;
  const worst = [...(report ?? [])]
    .sort((a, b) => b.lost - a.lost)
    .slice(0, 3)
    .filter((it) => it.lost > 0.02);
  const sum = worst.reduce((total, it) => total + it.lost, 0);
  return (
    <div className="summary">
      <strong
        style={{
          color: lost > 0.005 ? "var(--accent)" : lost < -0.005 ? "var(--good)" : undefined,
        }}
      >
        {lapTime(Math.abs(lost), 2)}
        <small>s {lost >= 0 ? words.tile.toFind : words.tile.faster}</small>
      </strong>
      <div>
        <p>
          {words.common.lap} {own.lap} <b className="figure">{lapTime(mine)}</b>{" "}
          {words.laps.against} {words.common.lap} {reference.lap}{" "}
          <b className="figure">{lapTime(theirs)}</b>
        </p>
        {worst.length > 0 && (
          <p>
            <b className="figure">{lapTime(sum, 2)} s</b> {words.tile.ofItIn}{" "}
            <b>{worst.map((it) => it.name).join(", ")}</b>
          </p>
        )}
      </div>
    </div>
  );
}

export const summary = kind({ icon: "summary", settings: {}, View: Summary });

/* Statistics of channels. */

const SHOWN = ["max", "min", "mean"] as const;

export interface ReportSettings {
  rows: { channel: string; show: (typeof SHOWN)[number] }[];
  condition?: string;
  /** Only the part of the laps that the plots show. */
  view?: boolean;
}

/** Changes a while after the view stopped changing. */
function useSettledRange(on: boolean): [number, number] | null {
  const [settled, setSettled] = useState<[number, number] | null>(null);
  useEffect(() => {
    if (!on) {
      setSettled(null);
      return;
    }
    const read = () => {
      const now = range.get();
      setSettled(now && [now[0], now[1]]);
    };
    read();
    let timer = 0;
    const stop = range.subscribe(() => {
      window.clearTimeout(timer);
      timer = window.setTimeout(read, 150);
    });
    return () => {
      window.clearTimeout(timer);
      stop();
    };
  }, [on]);
  return settled;
}

function Report({ settings, configure }: TileProps<ReportSettings>) {
  const words = useText();
  const laps = useLaps();
  const axis = useAxis();
  const part = useSettledRange(settings.view ?? false);
  const looks = useLooks(settings.rows.map((it) => it.channel));
  const { own, reference } = usePair();
  const channels = [...new Set(settings.rows.map((it) => it.channel))];
  const requests = laps.map(
    (lap): Extract<Request, { do: "stats" }> => ({
      do: "stats",
      id: lap.session,
      parts: [{ lap: lap.lap, axis, range: part }],
      channels,
      condition: settings.condition ?? null,
    }),
  );
  const answers = useAnswers(requests);
  const value = (lap: ShownLap | undefined, row: ReportSettings["rows"][number]) => {
    const stats: Stats | null | undefined =
      lap && answers[laps.indexOf(lap)]?.[0]?.[channels.indexOf(row.channel)];
    return stats ? stats[row.show] : null;
  };
  const add = async () => {
    const channel = await chooseChannel();
    if (channel) configure({ rows: [...settings.rows, { channel, show: "max" }] });
  };
  return (
    <div className="scroll">
      <table>
        <thead>
          <tr>
            <th>{words.tile.channel}</th>
            {laps.map((lap) => (
              <th key={lapKey(lap)}>
                {words.common.lap} {lap.lap || "–"}
              </th>
            ))}
            {reference && <th>{words.tile.difference}</th>}
          </tr>
        </thead>
        <tbody>
          {settings.rows.map((row, index) => {
            const look = looks[index];
            if (!look?.there) return null;
            const [mine, theirs] = [value(own, row), value(reference, row)];
            return (
              <tr
                key={`${row.channel}/${row.show}`}
                onContextMenu={(event) => {
                  event.preventDefault();
                  const change = (rows: ReportSettings["rows"]) => configure({ rows });
                  openMenu(event, [
                    ...SHOWN.map((show) => ({
                      text: words.tile[show],
                      off: show === row.show,
                      do: () =>
                        change(settings.rows.map((it) => (it === row ? { ...it, show } : it))),
                    })),
                    "line",
                    {
                      text: words.tile.removeChannel,
                      do: () => change(settings.rows.filter((it) => it !== row)),
                    },
                  ]);
                }}
              >
                <td>
                  {look.name}{" "}
                  <span className="quiet">
                    {words.tile[row.show].toLowerCase()} {look.unit}
                  </span>
                </td>
                {laps.map((lap) => (
                  <td key={lapKey(lap)} className="figure" style={colourOf(lap)}>
                    {number(value(lap, row), look.decimals)}
                  </td>
                ))}
                {reference && (
                  <td className="figure">
                    {mine !== null && theirs !== null ? signed(mine - theirs, look.decimals) : "–"}
                  </td>
                )}
              </tr>
            );
          })}
        </tbody>
      </table>
      <button type="button" className="button plain" onClick={() => void add()}>
        <Icon name="plus" size={14} /> {words.tile.channel}
      </button>
    </div>
  );
}

/** A formula that says which moments count. */
export function ConditionField({
  value,
  onCommit,
}: {
  value: string | undefined;
  onCommit: (value: string | undefined) => void;
}) {
  const words = useText();
  return (
    <Field label={words.tile.condition}>
      <TextInput
        value={value ?? ""}
        placeholder="speed > 100 km/h"
        onCommit={(it) => onCommit(it.trim() || undefined)}
      />
    </Field>
  );
}

function ReportOptions({ settings, configure }: TileProps<ReportSettings>) {
  const words = useText();
  const looks = useLooks(settings.rows.map((it) => it.channel));
  return (
    <>
      {settings.rows.map((row, index) => (
        <div key={`${row.channel}/${row.show}`} className="card">
          <div className="row">
            <b className="grow">{looks[index]?.name}</b>
            <button
              type="button"
              className="button plain"
              aria-label={words.tile.removeChannel}
              onClick={() => configure({ rows: settings.rows.filter((it) => it !== row) })}
            >
              <Icon name="close" size={14} />
            </button>
          </div>
          <Switch
            label={words.tile.show}
            value={row.show}
            options={SHOWN.map((it) => [it, words.tile[it]])}
            onChange={(show) =>
              configure({ rows: settings.rows.map((it) => (it === row ? { ...it, show } : it)) })
            }
          />
        </div>
      ))}
      <ConditionField
        value={settings.condition}
        onCommit={(condition) => configure({ condition })}
      />
      <Field label={words.tile.onlyView} inline>
        <input
          type="checkbox"
          checked={settings.view ?? false}
          onChange={(event) => configure({ view: event.target.checked })}
        />
      </Field>
    </>
  );
}

function ReportSubtitle({ settings }: TileProps<ReportSettings>) {
  const words = useText();
  const parts = [settings.condition, settings.view ? words.tile.onlyView : undefined];
  return <span className="quiet">{parts.filter(Boolean).join(" · ")}</span>;
}

export const report = kind<ReportSettings>({
  icon: "report",
  settings: {
    rows: [
      { channel: "speed", show: "max" },
      { channel: "speed", show: "min" },
    ],
  },
  View: Report,
  Options: ReportOptions,
  Subtitle: ReportSubtitle,
});

/* Notes. */

function Notes() {
  const words = useText();
  const session = useStudio((state) => (state.session ? state.sessions[state.session] : undefined));
  const [draft, setDraft] = useState(session?.notes ?? "");
  useEffect(() => setDraft(session?.notes ?? ""), [session?.notes]);
  if (!session) return null;
  return (
    <textarea
      className="input"
      style={{ height: "100%", border: 0, borderRadius: 0, background: "none", padding: 12 }}
      aria-label={words.tiles.notes}
      value={draft}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={() => {
        if (draft !== session.notes) void saveSession({ ...session, notes: draft });
      }}
    />
  );
}

export const notes = kind({ icon: "notes", settings: {}, View: Notes });
