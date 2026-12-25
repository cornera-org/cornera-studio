import { useCallback, useEffect, useMemo, useRef } from "react";
import { number, signed } from "../i18n/format.ts";
import { Field } from "../parts/fields.tsx";
import { Icon } from "../parts/icons.tsx";
import { colours, FONT, lapColour } from "../plot/colours.ts";
import { forget, nextFrame } from "../plot/frame.ts";
import type { Line } from "../plot/line.ts";
import { niceRange, niceStep, ticks } from "../plot/scale.ts";
import { type Paint, Surface } from "../plot/surface.tsx";
import { DELTA } from "../service/lines.ts";
import { cursor, useText } from "../state/studio.ts";
import { chooseChannel } from "./channels.ts";
import {
  type ChannelLook,
  useAxis,
  useLaps,
  useLines,
  useLook,
  useLooks,
  usePair,
} from "./hooks.ts";
import { kind, type TileProps } from "./kinds.ts";
import { ConditionField } from "./tables.tsx";

/** The text of a condition as a channel that is 1 where it holds. */
const asChannel = (condition: string | undefined) => (condition ? [`=${condition}`] : []);

function ChannelField({
  label,
  id,
  onChange,
}: {
  label: string;
  id: string;
  onChange: (id: string) => void;
}) {
  const look = useLook(id);
  const pick = async () => {
    const channel = await chooseChannel();
    if (channel) onChange(channel);
  };
  return (
    <Field label={label} inline>
      <button type="button" className="button" onClick={() => void pick()}>
        {look.name}
      </button>
    </Field>
  );
}

function Missing({ look }: { look: ChannelLook }) {
  const words = useText();
  return (
    <div className="empty">
      <b>{look.name}</b>
      <span>{words.tile.noChannel}</span>
    </div>
  );
}

/* Histogram. */

export interface HistogramSettings {
  channel: string;
  condition?: string;
}

/** The share of the time that the values spend in each bin, in percent. */
export function countBins(
  line: Line,
  condition: Line | null | undefined,
  from: number,
  size: number,
  count: number,
): number[] {
  const bins = new Array<number>(count).fill(0);
  let total = 0;
  for (let index = 0; index < line.values.length; index++) {
    const value = line.values[index] as number;
    if (Number.isNaN(value) || (condition && !(condition.values[index] as number))) continue;
    total++;
    const bin = Math.floor((value - from) / size);
    if (bin >= 0 && bin < count) bins[bin] = (bins[bin] ?? 0) + 1;
  }
  return bins.map((it) => (total > 0 ? (it / total) * 100 : 0));
}

function Histogram({ settings }: TileProps<HistogramSettings>) {
  const laps = useLaps();
  const words = useText();
  const look = useLook(settings.channel);
  const channels = [settings.channel, ...asChannel(settings.condition)];
  const [lines, conditions] = useLines(laps, "time", channels);

  const bars = useMemo(() => {
    const there = (lines ?? []).filter((it): it is Line => it != null && it.min <= it.max);
    if (there.length === 0) return null;
    const range = niceRange(
      Math.min(...there.map((it) => it.min)),
      Math.max(...there.map((it) => it.max)),
    );
    const size = niceStep(range[1] - range[0], 18);
    const from = Math.floor(range[0] / size) * size;
    const count = Math.max(1, Math.ceil((range[1] - from) / size - 1e-6));
    const shares = laps.map((_, lap) => {
      const line = lines?.[lap];
      return line ? countBins(line, conditions?.[lap], from, size, count) : [];
    });
    return { from, size, count, shares, most: Math.max(1, ...shares.flat()) };
  }, [lines, conditions, laps]);

  const paint = useCallback<Paint>(
    (context, width, height) => {
      if (!bars) return;
      const theme = colours.get();
      const [left, right, top, bottom] = [46, 12, 14, 42];
      const [inner, tall] = [width - left - right, height - top - bottom];
      const step = niceStep(bars.most, Math.max(2, tall / 38));
      const high = Math.max(step, Math.ceil(bars.most / step) * step);
      context.font = FONT;
      context.textBaseline = "middle";
      context.textAlign = "right";
      for (const share of ticks(0, high, step)) {
        const y = Math.round(top + tall - (share / high) * tall) + 0.5;
        context.fillStyle = theme.grid;
        context.fillRect(left, y, inner, 1);
        context.fillStyle = theme.muted;
        context.fillText(`${Number(share.toFixed(2))} %`, left - 7, y);
      }
      const bin = inner / bars.count;
      const each = (bin * 0.84) / laps.length;
      bars.shares.forEach((shares, lap) => {
        context.fillStyle = theme[lapColour(laps[lap]?.colour ?? 0)];
        shares.forEach((share, index) => {
          const tallness = (share / high) * tall;
          const x = left + index * bin + bin * 0.08 + lap * each;
          context.fillRect(x, top + tall - tallness, Math.max(1, each - 1), tallness);
        });
      });
      context.fillStyle = theme.muted;
      context.textAlign = "center";
      context.textBaseline = "top";
      const end = bars.from + bars.size * bars.count;
      const mark = niceStep(end - bars.from, Math.max(2, inner / 70));
      const decimals = Math.max(0, -Math.floor(Math.log10(mark) + 1e-9));
      for (const value of ticks(bars.from, end, mark)) {
        const x = left + ((value - bars.from) / (end - bars.from)) * inner;
        context.fillText(number(value, decimals), x, top + tall + 6);
      }
      context.font = FONT.replace(/".*/, '"Barlow", sans-serif');
      const label = [look.unit, words.tile.shareOfTime].filter(Boolean).join(" · ");
      context.fillText(label, left + inner / 2, height - 17);
    },
    [bars, laps, look, words],
  );
  if (!look.there) return <Missing look={look} />;
  return <Surface paint={paint} />;
}

export const histogram = kind<HistogramSettings>({
  icon: "histogram",
  settings: { channel: "speed" },
  View: Histogram,
  Options({ settings, configure }) {
    const words = useText();
    return (
      <>
        <ChannelField
          label={words.tile.channel}
          id={settings.channel}
          onChange={(channel) => configure({ channel })}
        />
        <ConditionField
          value={settings.condition}
          onCommit={(condition) => configure({ condition })}
        />
      </>
    );
  },
  Subtitle({ settings }) {
    const look = useLook(settings.channel);
    return (
      <span className="quiet">{[look.name, settings.condition].filter(Boolean).join(" · ")}</span>
    );
  },
  legend: true,
  needs: ({ channel, condition }) => ({
    channels: [channel, ...asChannel(condition)],
    time: true,
  }),
});

/* One channel over another one. */

export interface ScatterSettings {
  x: string;
  y: string;
  /** The same scale both ways, with rings around the middle. */
  circle?: boolean;
  condition?: string;
}

/** Points a second. More only hide each other. */
const DENSITY = 25;

function Scatter({ settings }: TileProps<ScatterSettings>) {
  const laps = useLaps();
  const axis = useAxis();
  const [across, up] = useLooks([settings.x, settings.y]) as [ChannelLook, ChannelLook];
  const channels = [settings.x, settings.y, ...asChannel(settings.condition)];
  const [xs, ys, conditions] = useLines(laps, "time", channels);
  // For the cursor, on the axis that it is on.
  const [cx, cy] = useLines(laps, axis, [settings.x, settings.y]);
  const over = useRef<HTMLDivElement>(null);
  const placed = useRef<((x: number, y: number) => [number, number]) | null>(null);

  const scale = useMemo(() => {
    const span = (lines: (Line | null | undefined)[] | undefined) => {
      const there = (lines ?? []).filter((it): it is Line => it != null && it.min <= it.max);
      return niceRange(
        Math.min(...there.map((it) => it.min)),
        Math.max(...there.map((it) => it.max)),
      );
    };
    const [x, y] = [span(xs), span(ys)];
    if (!settings.circle) return { x, y };
    const reach = Math.max(...x.map(Math.abs), ...y.map(Math.abs));
    return { x: [-reach, reach], y: [-reach, reach] };
  }, [xs, ys, settings.circle]);

  const follow = useCallback(() => {
    const marks = over.current?.children;
    const place = cursor.get();
    if (!marks) return;
    laps.forEach((_, index) => {
      const mark = marks[index] as HTMLElement | undefined;
      const x = place === null ? null : cx?.[index]?.at(place);
      const y = place === null ? null : cy?.[index]?.at(place);
      const at = x != null && y != null ? placed.current?.(x, y) : null;
      if (!mark) return;
      mark.hidden = !at;
      if (at) mark.style.transform = `translate(${at[0]}px, ${at[1]}px)`;
    });
  }, [laps, cx, cy]);

  const paint = useCallback<Paint>(
    (context, width, height) => {
      const theme = colours.get();
      const margin = settings.circle ? 26 : 0;
      const [left, right, top, bottom] = margin
        ? [margin, margin, margin, margin]
        : [54, 14, 14, 42];
      const [inner, tall] = [width - left - right, height - top - bottom];
      const { x, y } = scale as { x: [number, number]; y: [number, number] };
      const unit = Math.min(inner, tall);
      const at = settings.circle
        ? (a: number, b: number): [number, number] => [
            width / 2 + ((a / x[1]) * unit) / 2,
            height / 2 - ((b / y[1]) * unit) / 2,
          ]
        : (a: number, b: number): [number, number] => [
            left + ((a - x[0]) / (x[1] - x[0])) * inner,
            top + tall - ((b - y[0]) / (y[1] - y[0])) * tall,
          ];
      placed.current = at;
      context.font = FONT;
      context.strokeStyle = theme.line;
      context.fillStyle = theme.muted;
      context.lineWidth = 1;
      if (settings.circle) {
        const [middle, centre] = at(0, 0);
        const step = niceStep(x[1], 3);
        context.textAlign = "left";
        context.textBaseline = "bottom";
        for (const ring of ticks(step, x[1], step)) {
          const radius = ((ring / x[1]) * unit) / 2;
          context.beginPath();
          context.arc(middle, centre, radius, 0, 2 * Math.PI);
          context.stroke();
          context.fillText(
            `${Number(ring.toFixed(3))} ${across.unit}`,
            middle + 5,
            centre - radius,
          );
        }
        context.beginPath();
        context.moveTo(middle - unit / 2, centre);
        context.lineTo(middle + unit / 2, centre);
        context.moveTo(middle, centre - unit / 2);
        context.lineTo(middle, centre + unit / 2);
        context.stroke();
      } else {
        const stepX = niceStep(x[1] - x[0], Math.max(2, inner / 80));
        const stepY = niceStep(y[1] - y[0], Math.max(2, tall / 45));
        const digits = (step: number) => Math.max(0, -Math.floor(Math.log10(step) + 1e-9));
        context.textAlign = "center";
        context.textBaseline = "top";
        context.beginPath();
        for (const value of ticks(x[0], x[1], stepX)) {
          const [px] = at(value, y[0]);
          context.moveTo(Math.round(px) + 0.5, top);
          context.lineTo(Math.round(px) + 0.5, top + tall);
          context.fillText(number(value, digits(stepX)), px, top + tall + 6);
        }
        context.textAlign = "right";
        context.textBaseline = "middle";
        for (const value of ticks(y[0], y[1], stepY)) {
          const [, py] = at(x[0], value);
          context.moveTo(left, Math.round(py) + 0.5);
          context.lineTo(left + inner, Math.round(py) + 0.5);
          context.fillText(number(value, digits(stepY)), left - 7, py);
        }
        context.strokeStyle = theme.grid;
        context.stroke();
        context.textAlign = "center";
        context.textBaseline = "top";
        context.fillText(across.unit, left + inner / 2, height - 17);
      }
      context.globalAlpha = 0.55;
      laps.forEach((lap, index) => {
        const [a, b, condition] = [xs?.[index], ys?.[index], conditions?.[index]];
        if (!a || !b) return;
        context.fillStyle = theme[lapColour(lap.colour)];
        const every = Math.max(1, Math.round(1 / DENSITY / a.step));
        for (let row = 0; row < a.values.length; row += every) {
          if (condition && !(condition.values[row] as number)) continue;
          const [px, py] = at(a.values[row] as number, b.values[row] as number);
          context.fillRect(px - 1.5, py - 1.5, 3, 3);
        }
      });
      context.globalAlpha = 1;
      follow();
    },
    [xs, ys, conditions, laps, scale, settings.circle, across, follow],
  );

  useEffect(() => {
    const soon = () => nextFrame(follow);
    const stop = cursor.subscribe(soon);
    return () => {
      stop();
      forget(follow);
    };
  }, [follow]);

  if (!across.there) return <Missing look={across} />;
  if (!up.there) return <Missing look={up} />;
  return (
    <Surface paint={paint}>
      <div ref={over} className="over">
        {laps.map((lap) => (
          <i
            key={lap.colour}
            className="marker"
            style={{ "--colour": `var(--${lapColour(lap.colour)})` } as React.CSSProperties}
            hidden
          />
        ))}
      </div>
    </Surface>
  );
}

export const scatter = kind<ScatterSettings>({
  icon: "scatter",
  settings: { x: "speed", y: "rpm" },
  View: Scatter,
  Options({ settings, configure }) {
    const words = useText();
    return (
      <>
        <ChannelField label={words.tile.y} id={settings.y} onChange={(y) => configure({ y })} />
        <ChannelField label={words.tile.x} id={settings.x} onChange={(x) => configure({ x })} />
        <Field label={words.tile.circle} inline>
          <input
            type="checkbox"
            checked={settings.circle ?? false}
            onChange={(event) => configure({ circle: event.target.checked })}
          />
        </Field>
        <ConditionField
          value={settings.condition}
          onCommit={(condition) => configure({ condition })}
        />
      </>
    );
  },
  Subtitle({ settings }) {
    const [x, y] = useLooks([settings.x, settings.y]);
    return (
      <span className="quiet">
        {y?.name} / {x?.name}
      </span>
    );
  },
  legend: true,
  needs: ({ x, y, condition }) => ({ channels: [x, y, ...asChannel(condition)], time: true }),
});

/* Numbers at the cursor. */

export interface ValuesSettings {
  channels: string[];
}

function Values({ settings }: TileProps<ValuesSettings>) {
  const laps = useLaps();
  const axis = useAxis();
  const { own, reference } = usePair();
  const words = useText();
  const all = useLooks(settings.channels);
  const looks = useMemo(() => all.filter((it) => it.there), [all]);
  const channels = useMemo(() => looks.map((it) => it.id), [looks]);
  const lines = useLines(laps, axis, channels);
  const box = useRef<HTMLDivElement>(null);
  const main = own ? laps.indexOf(own) : 0;
  const refIndex = reference ? laps.indexOf(reference) : -1;

  const follow = useCallback(() => {
    const place = cursor.get() ?? 0;
    const outputs = box.current?.querySelectorAll("output");
    const deltas = box.current?.querySelectorAll<HTMLElement>(".val-delta");
    looks.forEach((look, index) => {
      const line = lines[index]?.[main];
      const output = outputs?.[index];
      if (!output) return;
      const value = line ? (look.step ? line.near(place) : line.at(place)) : null;
      output.textContent = (look.id === DELTA ? signed : number)(value, look.decimals);
      const deltaEl = deltas?.[index];
      if (!deltaEl) return;
      if (refIndex < 0 || look.id === DELTA) {
        deltaEl.textContent = "";
        return;
      }
      const refLine = lines[index]?.[refIndex];
      const refVal = refLine ? (look.step ? refLine.near(place) : refLine.at(place)) : null;
      if (value !== null && refVal !== null) {
        deltaEl.textContent = signed(value - refVal, look.decimals);
      } else {
        deltaEl.textContent = "";
      }
    });
  }, [looks, lines, main, refIndex]);

  useEffect(() => {
    follow();
    const soon = () => nextFrame(follow);
    const stop = cursor.subscribe(soon);
    return () => {
      stop();
      forget(follow);
    };
  }, [follow]);

  if (looks.length === 0) {
    return (
      <div className="empty">
        <span>{words.tile.noChannel}</span>
      </div>
    );
  }
  return (
    <div ref={box} className="values" style={{ containerType: "size" }}>
      {looks.map((look) => (
        <div key={look.id}>
          <output />
          {reference && own !== reference && <small className="val-delta" />}
          <span className="quiet">
            {look.name}
            {look.unit && look.name.toLowerCase() !== look.unit.toLowerCase()
              ? ` ${look.unit}`
              : ""}
          </span>
        </div>
      ))}
    </div>
  );
}

export const values = kind<ValuesSettings>({
  icon: "values",
  settings: { channels: ["speed"] },
  View: Values,
  Options({ settings, configure }) {
    const words = useText();
    const looks = useLooks(settings.channels);
    const add = async () => {
      const channel = await chooseChannel(true);
      if (channel && !settings.channels.includes(channel)) {
        configure({ channels: [...settings.channels, channel] });
      }
    };
    return (
      <>
        {looks.map((look) => (
          <div key={look.id} className="row">
            <b className="grow">{look.name}</b>
            <button
              type="button"
              className="button plain"
              aria-label={words.tile.removeChannel}
              onClick={() =>
                configure({ channels: settings.channels.filter((it) => it !== look.id) })
              }
            >
              <Icon name="close" size={14} />
            </button>
          </div>
        ))}
        <button type="button" className="button" onClick={() => void add()}>
          {words.tile.addChannel}
        </button>
      </>
    );
  },
  needs: ({ channels }) => ({ channels }),
});
