import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { lapTime, metres, number, signed } from "../i18n/format.ts";
import { Field, NumberInput } from "../parts/fields.tsx";
import { Icon } from "../parts/icons.tsx";
import { openMenu } from "../parts/menu.tsx";
import { colours, FONT, lapColour } from "../plot/colours.ts";
import { type Area, fillTo, trace } from "../plot/draw.ts";
import { forget, nextFrame } from "../plot/frame.ts";
import { attachGestures } from "../plot/gestures.ts";
import type { Line } from "../plot/line.ts";
import { niceRange, niceStep, niceTimeStep, placesOf, ticks } from "../plot/scale.ts";
import { type Paint, Surface, type SurfaceHandle } from "../plot/surface.tsx";
import { DELTA } from "../service/lines.ts";
import {
  datum,
  fit,
  isPinned,
  markDatum,
  moveTo,
  pan,
  pin,
  pinned,
  pointAt,
  setDatum,
  view,
  zoom,
  zoomDatum,
} from "../state/moves.ts";
import { playing, stopPlayback } from "../state/playback.ts";
import {
  cursor,
  fitText,
  range,
  type Studio,
  shownLaps,
  text,
  useStudio,
  useText,
} from "../state/studio.ts";
import type { Pane } from "../state/workbook.ts";
import { chooseChannel } from "./channels.ts";
import { type ChannelLook, useAxis, useLaps, useLines, useLooks } from "./hooks.ts";
import { kind, type TileProps } from "./kinds.ts";

export interface TracesSettings {
  panes: Pane[];
  /** Shows other channels of a session that has none of these. */
  others?: boolean;
}

/** How many of them. */
const OTHERS = 6;

const LEFT = 58;
/** The least that a pane of time differences shows, in seconds. Two laps that
 * are the same are a flat line then, and not enlarged noise. */
const LEAST = 0.05;
const RIGHT = 10;
const TOP = 22;
const BOTTOM = 26;
const GAP = 6;

/** Top and height of each pane. */
export function placePanes(height: number, panes: Pane[]): { y: number; height: number }[] {
  const total = panes.reduce((sum, it) => sum + it.height, 0);
  const room = Math.max(0, height - TOP - BOTTOM - GAP * (panes.length - 1));
  let y = TOP;
  return panes.map((it) => {
    const place = { y, height: (room * it.height) / total };
    y += place.height + GAP;
    return place;
  });
}

function scaleOf(pane: Pane, looks: ChannelLook[], lines: (Line | null | undefined)[]) {
  let low = Number.POSITIVE_INFINITY;
  let high = Number.NEGATIVE_INFINITY;
  for (const line of lines) {
    if (line && line.min <= line.max) {
      low = Math.min(low, line.min);
      high = Math.max(high, line.max);
    }
  }
  if (looks.some((it) => it.id === DELTA)) {
    [low, high] = [Math.min(low, 0), Math.max(high, 0)];
    if (high - low < LEAST) [low, high] = [low - LEAST, high + LEAST];
  }
  const nice = niceRange(low, high);
  const known = (part: "min" | "max") => pane[part] ?? looks[0]?.[part];
  return { low: known("min") ?? nice[0], high: known("max") ?? nice[1] };
}

export function placeText(place: number, axis: "distance" | "time", step = 1): string {
  return axis === "distance" ? metres(place, step) : lapTime(place, step < 1 ? 1 : 0);
}

/** Panes for what there is, if a session has none of the channels that should
 * be here: one of a new product has something to show at once, too. */
export function otherPanes(state: Studio, { panes, others }: TracesSettings): Pane[] {
  const [lap] = shownLaps(state);
  const channels = (lap && state.details[lap.session]?.channels) ?? [];
  const wanted = new Set(panes.flatMap((it) => it.channels));
  if (!others || channels.some((it) => wanted.has(it.id))) return [];
  const moving = channels.filter((it) => (it.min ?? 0) < (it.max ?? 0));
  return moving.slice(0, OTHERS).map((it) => ({ channels: [it.id], height: 1 }));
}

function Traces({ settings, configure }: TileProps<TracesSettings>) {
  const words = useText();
  const laps = useLaps();
  const axis = useAxis();
  const others = useStudio((state) => JSON.stringify(otherPanes(state, settings)));
  const all = useMemo(
    () => [...settings.panes, ...(JSON.parse(others) as Pane[])],
    [settings.panes, others],
  );
  const allLooks = useLooks(all.flatMap((it) => it.channels));

  // Panes without any of their channels stay away, and keep their settings.
  const panes = useMemo(() => {
    const look = new Map(allLooks.map((it) => [it.id, it]));
    return all.flatMap((pane, index) => {
      const looks = pane.channels.flatMap((id) => look.get(id) ?? []).filter((it) => it.there);
      return looks.length > 0 ? [{ pane, index, looks }] : [];
    });
  }, [all, allLooks]);
  const channels = useMemo(() => panes.flatMap((it) => it.looks.map((look) => look.id)), [panes]);
  const lines = useLines(laps, axis, channels);

  /** What there is to draw in each pane. */
  const drawn = useMemo(() => {
    let next = 0;
    return panes.map(({ pane, index, looks }) => {
      const own = looks.flatMap((look, channel) =>
        (lines[next + channel] ?? []).map((line, lap) => ({ line, look, channel, lap })),
      );
      next += looks.length;
      return {
        pane,
        index,
        looks,
        own,
        scale: scaleOf(
          pane,
          looks,
          own.map((it) => it.line),
        ),
      };
    });
  }, [panes, lines]);

  const corners = useStudio((state) =>
    axis === "distance" && laps[0] ? state.details[laps[0].session]?.track?.corners : undefined,
  );
  const sectors = useStudio((state) =>
    axis === "distance" && laps[0] ? state.details[laps[0].session]?.track?.sectors : undefined,
  );

  const surface = useRef<SurfaceHandle>(null);
  const box = useRef<HTMLDivElement>(null);
  const over = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const showExtrema = useStudio((state) => state.showExtrema);

  const paint = useCallback<Paint>(
    (context, width, height) => {
      setSize((it) => (it.width === width && it.height === height ? it : { width, height }));
      const theme = colours.get();
      const [from, to] = view();
      const across = (width - LEFT - RIGHT) / (to - from);
      const places = placePanes(
        height,
        drawn.map((it) => it.pane),
      );
      const round = axis === "time" ? niceTimeStep : niceStep;
      const step = round(to - from, Math.max(2, (width - LEFT - RIGHT) / 110));
      const marks = ticks(from, to, step);
      const at = (place: number) => LEFT + (place - from) * across;
      const inside = (place: number) => place >= from && place <= to;
      context.font = FONT;

      drawn.forEach(({ pane, own, scale, looks }, index) => {
        const place = places[index];
        if (!place || place.height < 4) return;
        const { low, high } = scale;
        const area: Area = { x: LEFT, width: width - LEFT - RIGHT, ...place, from, to, low, high };
        context.fillStyle = theme.plot;
        context.fillRect(area.x, area.y, area.width, area.height);
        context.strokeStyle = theme.line;
        context.lineWidth = 1;
        context.strokeRect(area.x + 0.5, area.y + 0.5, area.width - 1, area.height - 1);

        const up = area.height / (high - low);
        const level = (value: number) => area.y + area.height - (value - low) * up;
        const rows = niceStep(high - low, Math.max(1, place.height / 42));
        context.beginPath();
        for (const mark of marks) {
          context.moveTo(Math.round(at(mark)) + 0.5, area.y);
          context.lineTo(Math.round(at(mark)) + 0.5, area.y + area.height);
        }
        for (const value of ticks(low, high, rows)) {
          context.moveTo(area.x, Math.round(level(value)) + 0.5);
          context.lineTo(area.x + area.width, Math.round(level(value)) + 0.5);
        }
        context.strokeStyle = theme.grid;
        context.lineWidth = 1;
        context.stroke();
        if (sectors) {
          context.beginPath();
          context.setLineDash([3, 4]);
          for (const sector of sectors.filter(inside)) {
            context.moveTo(Math.round(at(sector)) + 0.5, area.y);
            context.lineTo(Math.round(at(sector)) + 0.5, area.y + area.height);
          }
          context.strokeStyle = theme.muted;
          context.stroke();
          context.setLineDash([]);
        }
        if (low < 0 && high > 0) {
          context.fillStyle = theme.muted;
          context.fillRect(area.x, Math.round(level(0)), area.width, 1);
        }

        context.fillStyle = theme.muted;
        context.textAlign = "right";
        const decimals = Math.max(placesOf(low), placesOf(high));
        context.textBaseline = "top";
        context.fillText(number(high, decimals), LEFT - 7, area.y + 2, LEFT - 9);
        context.textBaseline = "bottom";
        if (place.height > 30) {
          context.fillText(number(low, decimals), LEFT - 7, area.y + area.height - 1, LEFT - 9);
        }

        context.save();
        context.beginPath();
        context.rect(area.x, area.y, area.width, area.height);
        context.clip();
        context.lineJoin = "round";
        for (const { line, look, channel, lap } of own) {
          if (!line) continue;
          const ref = laps[lap];
          const colour = theme[lapColour(ref?.colour ?? 0)];
          const isTwoLapDelta = look.id === DELTA && laps.length === 2;
          if (isTwoLapDelta) {
            const zeroY = Math.max(area.y, Math.min(area.y + area.height, level(0)));
            const paintSide = (y: number, h: number, stroke: string) => {
              if (h <= 0) return;
              context.save();
              context.beginPath();
              context.rect(area.x, y, area.width, h);
              context.clip();
              context.beginPath();
              trace(context, line, area);
              context.strokeStyle = stroke;
              context.lineWidth = 1.6;
              context.stroke();
              if (pane.fill && ref === laps.at(-1) && looks.length === 1) {
                fillTo(context, line, area, 0);
                context.globalAlpha = 0.18;
                context.fillStyle = stroke;
                context.fill();
                context.globalAlpha = 1;
              }
              context.restore();
            };
            paintSide(area.y, zeroY - area.y, theme.bad);
            paintSide(zeroY, area.y + area.height - zeroY, theme.good);
          } else {
            context.beginPath();
            trace(context, line, area);
            context.strokeStyle = colour;
            // Several channels in a pane differ in their lines, laps in colours.
            context.setLineDash(channel === 0 ? [] : [6 - channel, 3 + channel]);
            context.lineWidth = 1.6;
            context.stroke();
            context.setLineDash([]);
            if (pane.fill && ref === laps.at(-1) && looks.length === 1) {
              fillTo(context, line, area, 0);
              context.globalAlpha = 0.18;
              context.fillStyle = context.strokeStyle;
              context.fill();
              context.globalAlpha = 1;
            }
          }
        }
        context.restore();

        if (showExtrema && place.height > 44) {
          const primary = own.findLast((it) => it.channel === 0 && it.line);
          if (primary?.line) {
            const line = primary.line;
            const firstIdx = Math.max(0, Math.floor(from / line.step));
            const lastIdx = Math.min(line.values.length - 1, Math.ceil(to / line.step));
            let minVal = Number.POSITIVE_INFINITY;
            let maxVal = Number.NEGATIVE_INFINITY;
            let minIdx = -1;
            let maxIdx = -1;
            for (let i = firstIdx; i <= lastIdx; i++) {
              const v = line.values[i];
              if (v === undefined || Number.isNaN(v)) continue;
              if (v < minVal) {
                minVal = v;
                minIdx = i;
              }
              if (v > maxVal) {
                maxVal = v;
                maxIdx = i;
              }
            }
            if (minIdx >= 0 && maxIdx >= 0 && maxVal > minVal) {
              const colour = theme[lapColour(laps[primary.lap]?.colour ?? 0)];
              const marker = (idx: number, val: number, top: boolean) => {
                const mx = at(idx * line.step);
                const my = level(val);
                context.beginPath();
                context.arc(mx, my, 3, 0, 2 * Math.PI);
                context.fillStyle = colour;
                context.fill();
                context.strokeStyle = theme.plot;
                context.lineWidth = 1.5;
                context.stroke();
                const label = number(val, primary.look.decimals);
                const tx = Math.max(area.x + 20, Math.min(area.x + area.width - 20, mx));
                const nearEdge = top ? my - area.y < 16 : area.y + area.height - my < 16;
                context.font = '500 10.5px "JetBrains Mono", ui-monospace, monospace';
                context.textAlign = "center";
                context.textBaseline = top
                  ? nearEdge
                    ? "top"
                    : "bottom"
                  : nearEdge
                    ? "bottom"
                    : "top";
                const ty = top ? (nearEdge ? my + 5 : my - 5) : nearEdge ? my - 5 : my + 5;
                context.strokeStyle = theme.plot;
                context.lineWidth = 3;
                context.strokeText(label, tx, ty);
                context.fillStyle = colour;
                context.fillText(label, tx, ty);
                context.font = FONT;
              };
              marker(maxIdx, maxVal, true);
              marker(minIdx, minVal, false);
            }
          }
        }
      });

      context.fillStyle = theme.muted;
      context.textBaseline = "alphabetic";
      context.textAlign = "center";
      for (const mark of marks) {
        const x = Math.max(LEFT + 12, Math.min(width - RIGHT - 16, at(mark)));
        context.fillText(placeText(mark, axis, step), x, height - 9);
      }
      let end = 0;
      for (const corner of corners?.filter((it) => inside(it.at)) ?? []) {
        const x = at(corner.at);
        const half = context.measureText(corner.name).width / 2;
        if (x - half < end + 6) continue;
        context.fillText(corner.name, x, TOP - 8);
        end = x + half;
      }
    },
    [drawn, laps, axis, corners, sectors, showExtrema],
  );

  const follow = useCallback(() => {
    const layer = over.current;
    if (!layer) return;
    const place = cursor.get();
    const refPlace = datum.get();
    const [from, to] = view();
    const inner = size.width - LEFT - RIGHT;
    const xOf = (p: number) => LEFT + ((p - from) / (to - from)) * inner;
    const mark = layer.querySelector<HTMLElement>(".cursorline");
    const seen = place !== null && place >= from && place <= to;
    if (mark) {
      mark.hidden = !seen;
      mark.classList.toggle("pinned", pinned.get());
      if (seen) {
        mark.style.transform = `translateX(${xOf(place)}px)`;
        const label = mark.firstElementChild;
        if (label) label.textContent = placeText(place, axis, axis === "time" ? 0.1 : 1);
      }
    }
    const datumLine = layer.querySelector<HTMLElement>(".datumline");
    const datumSeen = refPlace !== null && refPlace >= from && refPlace <= to;
    if (datumLine) {
      datumLine.hidden = !datumSeen;
      if (datumSeen) {
        datumLine.style.transform = `translateX(${xOf(refPlace)}px)`;
        const label = datumLine.firstElementChild;
        if (label) label.textContent = placeText(refPlace, axis, axis === "time" ? 0.1 : 1);
      }
    }
    const shade = layer.querySelector<HTMLElement>(".measure");
    if (shade) {
      const spanOn = refPlace !== null && place !== null && Math.abs(place - refPlace) > 1e-3;
      shade.hidden = !spanOn;
      if (spanOn && inner > 0) {
        const [a, b] = refPlace < place ? [refPlace, place] : [place, refPlace];
        const leftPx = Math.max(LEFT, xOf(a));
        const rightPx = Math.min(size.width - RIGHT, xOf(b));
        if (rightPx <= leftPx) {
          shade.hidden = true;
        } else {
          shade.style.transform = `translateX(${leftPx}px)`;
          shade.style.width = `${rightPx - leftPx}px`;
          const span = b - a;
          const label = shade.firstElementChild;
          if (label) {
            label.textContent =
              axis === "distance" ? `Δ ${metres(span)}` : `Δ ${span.toFixed(3)} s`;
          }
        }
      }
    }
    const pills = layer.querySelectorAll<HTMLElement>(".pane-values");
    for (const pill of pills) {
      pill.hidden = place === null;
    }
    const outputs = layer.querySelectorAll<HTMLElement>("output");
    const deltas = layer.querySelectorAll<HTMLElement>(".delta-val");
    let next = 0;
    drawn.forEach(({ own, looks }, paneIndex) => {
      for (const { line, look, lap } of own) {
        const output = outputs[next++];
        if (!output) continue;
        const value =
          place === null || !line ? null : look.step ? line.near(place) : line.at(place);
        const isTwoLapDelta = look.id === DELTA && laps.length === 2;
        const write = look.id === DELTA ? signed : number;
        const shown = value === null ? "" : write(value, look.decimals);
        if (output.textContent !== shown) output.textContent = shown;
        if (isTwoLapDelta) {
          output.style.color =
            value === null || Math.abs(value) <= 0.0005
              ? "var(--muted)"
              : value > 0
                ? "var(--bad)"
                : "var(--good)";
        } else {
          output.style.color = `var(--${lapColour(laps[lap]?.colour ?? 0)})`;
        }
      }
      const deltaEl = deltas[paneIndex];
      if (!deltaEl) return;
      if (refPlace !== null && place !== null) {
        const primary = own.findLast((it) => it.channel === 0 && it.line);
        const line = primary?.line;
        const look = primary?.look;
        const curVal = !line || !look ? null : look.step ? line.near(place) : line.at(place);
        const refVal = !line || !look ? null : look.step ? line.near(refPlace) : line.at(refPlace);
        if (curVal !== null && refVal !== null && look) {
          const diff = curVal - refVal;
          deltaEl.hidden = false;
          deltaEl.textContent = `Δ ${signed(diff, look.decimals)}`;
          deltaEl.style.color =
            look.id === DELTA
              ? diff > 0.0005
                ? "var(--bad)"
                : diff < -0.0005
                  ? "var(--good)"
                  : "var(--muted)"
              : "var(--accent)";
          return;
        }
      } else if (
        laps.length === 2 &&
        looks.length === 1 &&
        looks[0]?.id !== DELTA &&
        place !== null &&
        own[0]?.line &&
        own[1]?.line
      ) {
        const look = own[0].look;
        const a = look.step ? own[0].line.near(place) : own[0].line.at(place);
        const b = look.step ? own[1].line.near(place) : own[1].line.at(place);
        if (a !== null && b !== null) {
          deltaEl.hidden = false;
          deltaEl.textContent = `Δ ${signed(b - a, look.decimals)}`;
          deltaEl.style.color = "var(--muted)";
          return;
        }
      }
      deltaEl.hidden = true;
    });
  }, [drawn, axis, size.width, laps]);

  useEffect(() => {
    follow();
    const soon = () => nextFrame(follow);
    const stops = [
      cursor.subscribe(soon),
      datum.subscribe(soon),
      pinned.subscribe(soon),
      range.subscribe(soon),
      range.subscribe(() => surface.current?.draw()),
    ];
    return () => {
      for (const stop of stops) stop();
      forget(follow);
    };
  }, [follow]);

  const change = useCallback(
    (index: number, how: (pane: Pane) => Pane | null) =>
      configure({
        panes: all.flatMap((it, at) => (at === index ? (how(it) ?? []) : it)),
      }),
    [configure, all],
  );

  // Changes with every render, and the listeners below stay.
  const latest = useRef({ drawn, change, all, configure });
  latest.current = { drawn, change, all, configure };

  useEffect(() => {
    const element = box.current;
    if (!element) return;
    const inner = () => element.clientWidth - LEFT - RIGHT;
    const placeOf = (x: number) => {
      const [from, to] = view();
      return from + ((x - LEFT) / inner()) * (to - from);
    };
    return attachGestures(element, {
      hover: (x) => pointAt(x === null || x < LEFT ? null : placeOf(x)),
      pin: () => {
        if (playing.get()) stopPlayback();
        pin();
      },
      pan(pixels) {
        if (playing.get()) stopPlayback();
        const [from, to] = view();
        pan((-pixels / inner()) * (to - from));
      },
      zoom: (factor, x) => {
        if (playing.get()) stopPlayback();
        zoom(factor, placeOf(x));
      },
      fit,
      measure(from, to) {
        if (to === null) {
          setDatum(null);
          return;
        }
        if (playing.get()) stopPlayback();
        setDatum(placeOf(from));
        pin(true);
        moveTo(placeOf(to));
      },
      menu(event) {
        const it = latest.current;
        const state = useStudio.getState();
        const words = text();
        const y = event.clientY - element.getBoundingClientRect().top;
        const places = placePanes(
          element.clientHeight,
          it.drawn.map((one) => one.pane),
        );
        const hit = it.drawn[places.findIndex((one) => y < one.y + one.height + GAP)];
        const addPane = async () => {
          const channel = await chooseChannel(true);
          if (!channel) return;
          const added = { channels: [channel], height: 1 };
          const panes = [...it.all];
          panes.splice(hit ? hit.index + 1 : panes.length, 0, added);
          it.configure({ panes });
        };
        const addChannel = async () => {
          const channel = await chooseChannel(true);
          if (!channel || !hit) return;
          it.change(hit.index, (pane) => ({
            ...pane,
            channels: [...pane.channels.filter((id) => id !== channel), channel],
          }));
        };
        const hasDatum = datum.get() !== null;
        openMenu(event, [
          ...(hit
            ? [
                { text: words.tile.addChannel, key: "C", do: () => void addChannel() },
                ...hit.looks.map((look) => ({
                  text: `${words.tile.removeChannel}: ${look.name}`,
                  do: () =>
                    it.change(hit.index, (pane) => {
                      const channels = pane.channels.filter((id) => id !== look.id);
                      return channels.length > 0 ? { ...pane, channels } : null;
                    }),
                })),
                "line" as const,
              ]
            : []),
          { text: words.tile.addPane, do: () => void addPane() },
          "line",
          {
            text: hasDatum ? words.view.clearDatum : words.view.setDatum,
            key: "M",
            do: markDatum,
          },
          ...(hasDatum
            ? [{ text: words.view.zoomDatum, key: "↵", do: () => void zoomDatum() }]
            : []),
          {
            text: words.view.extrema,
            key: "V",
            colour: state.showExtrema ? "var(--accent)" : undefined,
            do: () => useStudio.setState(({ showExtrema }) => ({ showExtrema: !showExtrema })),
          },
          "line",
          { text: fitText(state), key: "F", do: fit },
        ]);
      },
    });
  }, []);

  useEffect(() => () => void (isPinned() && pin(false)), []);

  const places = placePanes(
    size.height,
    drawn.map((it) => it.pane),
  );
  return (
    <Surface paint={paint} handle={surface} box={box} className="surface live">
      <div ref={over} className="over">
        {drawn.map(({ index, looks, own }, at) => (
          <div key={index} className="pane" style={{ top: places[at]?.y }}>
            <span className="pane-title">
              {looks.map((look) => (
                <span key={look.id}>
                  <b>{look.name}</b> <small>{look.unit}</small>
                </span>
              ))}
            </span>
            <span className="grow" />
            <span className="pane-values" hidden>
              {own.map(({ look, lap }) => (
                <output
                  key={`${look.id}/${lap}`}
                  hidden={look.id === DELTA && laps[lap]?.colour === 0}
                  style={{ color: `var(--${lapColour(laps[lap]?.colour ?? 0)})` }}
                />
              ))}
              <span className="delta-val" hidden />
            </span>
          </div>
        ))}
        <div className="measure" style={{ top: TOP, bottom: BOTTOM }} hidden>
          <span />
        </div>
        <div className="datumline" style={{ height: size.height - BOTTOM }} hidden>
          <span />
        </div>
        <div className="cursorline" style={{ height: size.height - BOTTOM }} hidden>
          <span />
        </div>
      </div>
      {drawn.length === 0 && (
        <div className="empty">
          <span>{words.tile.noChannel}</span>
        </div>
      )}
    </Surface>
  );
}

function Options({ settings, configure }: TileProps<TracesSettings>) {
  const words = useText();
  const looks = useLooks(settings.panes.flatMap((it) => it.channels));
  const { panes } = settings;
  const change = (index: number, how: Partial<Pane> | null) =>
    configure({
      panes: panes.flatMap((it, at) => (at !== index ? it : how ? { ...it, ...how } : [])),
    });
  const add = async (index?: number) => {
    const channel = await chooseChannel(true);
    if (!channel) return;
    const pane = index === undefined ? undefined : panes[index];
    if (index === undefined || !pane)
      configure({ panes: [...panes, { channels: [channel], height: 1 }] });
    else change(index, { channels: [...pane.channels.filter((it) => it !== channel), channel] });
  };
  const move = (index: number, by: 1 | -1) => {
    const next = [...panes];
    if (!next[index + by]) return;
    next.splice(index + by, 0, ...next.splice(index, 1));
    configure({ panes: next });
  };
  return (
    <>
      {panes.map((pane, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: panes have no other name
        <div key={index} className="card">
          {pane.channels.map((id) => {
            const look = looks.find((it) => it.id === id);
            return (
              <div key={id} className="row">
                <b className="grow">{look?.name}</b>
                <button
                  type="button"
                  className="button plain"
                  aria-label={words.tile.removeChannel}
                  onClick={() => {
                    const channels = pane.channels.filter((it) => it !== id);
                    change(index, channels.length > 0 ? { channels } : null);
                  }}
                >
                  <Icon name="close" size={14} />
                </button>
              </div>
            );
          })}
          <Field label={words.tile.height} inline>
            <input
              type="range"
              min="0.3"
              max="3"
              step="0.1"
              value={pane.height}
              style={{ width: 118 }}
              onChange={(event) => change(index, { height: Number(event.target.value) })}
            />
          </Field>
          <Field label={words.tile.min} inline>
            <NumberInput
              value={pane.min}
              placeholder={words.tile.auto}
              onCommit={(min) => change(index, { min })}
            />
          </Field>
          <Field label={words.tile.max} inline>
            <NumberInput
              value={pane.max}
              placeholder={words.tile.auto}
              onCommit={(max) => change(index, { max })}
            />
          </Field>
          <Field label={words.tile.fill} inline>
            <input
              type="checkbox"
              checked={pane.fill ?? false}
              onChange={(event) => change(index, { fill: event.target.checked })}
            />
          </Field>
          <div className="row">
            <button type="button" className="button plain" onClick={() => void add(index)}>
              <Icon name="plus" size={14} /> {words.tile.channel}
            </button>
            <span className="grow" />
            {index > 0 && (
              <button
                type="button"
                className="button plain"
                aria-label="↑"
                onClick={() => move(index, -1)}
              >
                <Icon name="up" size={14} />
              </button>
            )}
            {index < panes.length - 1 && (
              <button
                type="button"
                className="button plain"
                aria-label="↓"
                onClick={() => move(index, 1)}
              >
                <Icon name="down" size={14} />
              </button>
            )}
          </div>
        </div>
      ))}
      <button type="button" className="button" onClick={() => void add()}>
        <Icon name="plus" size={14} /> {words.tile.addPane}
      </button>
      <Field label={words.tile.others} inline>
        <input
          type="checkbox"
          checked={settings.others ?? false}
          onChange={(event) => configure({ others: event.target.checked })}
        />
      </Field>
    </>
  );
}

export const traces = kind<TracesSettings>({
  icon: "traces",
  settings: { panes: [{ channels: ["speed"], height: 1 }], others: true },
  View: Traces,
  Options,
  legend: true,
  needs: (settings) => ({ channels: settings.panes.flatMap((it) => it.channels) }),
});
