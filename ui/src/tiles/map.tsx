import { useCallback, useEffect, useMemo, useRef } from "react";
import { number, signed } from "../i18n/format.ts";
import { Field } from "../parts/fields.tsx";
import { colours, FONT, lapColour, ramp } from "../plot/colours.ts";
import { forget, nextFrame } from "../plot/frame.ts";
import { paintGround } from "../plot/ground.ts";
import type { Line } from "../plot/line.ts";
import {
  beside,
  type Fit,
  fitRoute,
  nearest,
  type PlacedLabel,
  spot,
  spreadLabels,
} from "../plot/route.ts";
import { niceRange } from "../plot/scale.ts";
import { type Paint, Surface, type SurfaceHandle } from "../plot/surface.tsx";
import { imageOf } from "../service/images.ts";
import { DELTA } from "../service/lines.ts";
import { datum, pin, pointAt, showPart } from "../state/moves.ts";
import { cursor, range, text, useStudio, useText } from "../state/studio.ts";
import { chooseChannel } from "./channels.ts";
import { Credit, dim, OUTLINE, paintLabel, useGround } from "./ground.tsx";
import { useAnswer, useAxis, useLaps, useLines, useLook, usePair } from "./hooks.ts";
import { kind, type TileProps } from "./kinds.ts";

export interface MapSettings {
  /** A channel, or nothing for the colours of the laps. */
  colour?: string;
  /** Circles as large as the time that is lost in each corner. */
  corners?: boolean;
  /** Aerial images under it. */
  satellite?: boolean;
  /** Shows the part of the lap that is in view, and not all of it. */
  follow?: boolean;
}

/** Losing or gaining less than this, in seconds for each metre, is level. */
const LEVEL = 0.00025;
/** The radius from which on a circle has room for a number. */
const ROOMY = 21;
/** How long a piece of the way has one colour, in pixels. */
const PIECE = 3;

function useColour(settings: MapSettings, alone: boolean) {
  // Without a second lap there is no difference to show.
  return settings.colour === DELTA && alone ? undefined : settings.colour;
}

function TrackMap({ settings }: TileProps<MapSettings>) {
  const words = useText();
  const laps = useLaps();
  const axis = useAxis();
  const { own, reference } = usePair();
  const colour = useColour(settings, laps.length < 2);
  const look = useLook(colour ?? "speed");
  const channels = colour ? ["lap.x", "lap.y", colour] : ["lap.x", "lap.y"];
  const [xs, ys, values] = useLines(laps, axis, channels);
  const track = useStudio((state) => (own ? state.details[own.session]?.track : undefined));
  const main = own ? laps.indexOf(own) : -1;
  const [x, y] = [xs?.[main], ys?.[main]];
  const value = values?.[main];

  const report = useAnswer(
    settings.corners && own && reference && axis === "distance"
      ? {
          do: "corners" as const,
          id: own.session,
          lap: own.lap,
          other: reference.session,
          reference: reference.lap,
        }
      : null,
  );

  const surface = useRef<SurfaceHandle>(null);
  const over = useRef<HTMLDivElement>(null);
  const placed = useRef<Fit | null>(null);
  const origin = useStudio((state) => own && state.details[own.session]?.origin);
  const under = useGround(origin, settings.satellite, surface);
  const { ground } = under;

  const scale = useMemo(() => {
    if (!value) return null;
    const nice = niceRange(value.min, value.max);
    return [look.min ?? nice[0], look.max ?? nice[1]] as const;
  }, [value, look]);

  const paint = useCallback<Paint>(
    (context, width, height) => {
      if (!x || !y) return;
      const theme = colours.get();
      const margin = settings.corners ? 58 : 34;
      const fit = fitRoute(x, y, width, height, margin, settings.follow ? range.get() : null);
      placed.current = fit;
      if (ground) {
        const { origin, source } = ground;
        paintGround(context, fit, origin, source.finest, width, height, (square, need) =>
          imageOf(source.id, square, need),
        );
        dim(context, width, height);
      }
      const ink = ground ? "#fff" : theme.text;
      context.lineJoin = "round";
      context.lineCap = "round";

      /** Draws a part of the way, with one point for each few pixels. */
      const way = (east: Line, north: Line, from: number, to: number) => {
        const every = Math.max(1, Math.round(PIECE / fit.scale / speedOf(east, north)));
        const first = Math.max(0, Math.round(from / east.step));
        const last = Math.min(east.values.length - 1, Math.round(to / east.step));
        context.beginPath();
        for (let index = first; index <= last; index += every) {
          context.lineTo(
            fit.x + (east.values[index] as number) * fit.scale,
            fit.y - (north.values[index] as number) * fit.scale,
          );
        }
      };

      if (!ground) {
        way(x, y, 0, x.length);
        if (track) context.closePath();
        context.strokeStyle = theme.line;
        context.lineWidth = 11;
        context.stroke();
      }
      /** Lines need an edge to be seen on a photograph. */
      const edge = (width: number) => {
        if (!ground) return;
        context.strokeStyle = OUTLINE;
        context.lineWidth = width;
        context.stroke();
      };

      const [from, to] = range.get() ?? [0, x.length];
      if (!colour || !value || !scale) {
        laps.forEach((lap, index) => {
          const [east, north] = [xs?.[index], ys?.[index]];
          if (!east || !north) return;
          way(east, north, from, to);
          edge(5);
          context.strokeStyle = theme[lapColour(lap.colour)];
          context.lineWidth = 2;
          context.stroke();
        });
      } else {
        const paintFor = (place: number, next: number): string => {
          if (colour !== DELTA) {
            const now = value.at(place);
            return now === null ? theme.muted : ramp((now - scale[0]) / (scale[1] - scale[0]));
          }
          // Whether time is being lost here, and not how much was before.
          const reach = Math.max(12, next - place);
          const middle = (place + next) / 2;
          const before = value.at(Math.max(0, middle - reach));
          const after = value.at(Math.min(value.length, middle + reach));
          if (before === null || after === null) return theme.muted;
          const rate = (after - before) / (2 * reach);
          return rate > LEVEL ? theme.bad : rate < -LEVEL ? theme.good : theme.muted;
        };
        const size = (PIECE / fit.scale / speedOf(x, y)) * x.step;
        way(x, y, from, to);
        edge(7);
        context.lineWidth = 4;
        let start = from;
        let current = paintFor(from, from + size);
        for (let place = from + size; place < to; place += size) {
          const next = paintFor(place, place + size);
          if (next === current) continue;
          way(x, y, start, place + x.step);
          context.strokeStyle = current;
          context.stroke();
          start = place;
          current = next;
        }
        way(x, y, start, to);
        context.strokeStyle = current;
        context.stroke();
      }
      if (!track || axis !== "distance") return;

      const [start, ahead] = [spot(fit, x, y, 0), spot(fit, x, y, 12)];
      if (start && ahead) {
        const size = Math.hypot(ahead[0] - start[0], ahead[1] - start[1]) || 1;
        const [dx, dy] = [(ahead[0] - start[0]) / size, (ahead[1] - start[1]) / size];
        context.beginPath();
        context.moveTo(start[0] - dy * 10, start[1] + dx * 10);
        context.lineTo(start[0] + dy * 10, start[1] - dx * 10);
        edge(6);
        context.strokeStyle = ink;
        context.lineWidth = 3;
        context.stroke();
      }
      context.font = FONT;
      context.textAlign = "center";
      context.textBaseline = "middle";
      const worst = Math.max(0.1, ...(report ?? []).map((it) => Math.abs(it.lost)));
      const items: {
        corner: (typeof track.corners)[number];
        lost: number | undefined;
        placed: PlacedLabel;
      }[] = [];
      track.corners.forEach((corner, index) => {
        const lost = report?.[index]?.lost;
        const anchor = spot(fit, x, y, corner.at);
        const radius = lost === undefined ? 13 : 13 + 15 * Math.sqrt(Math.abs(lost) / worst);
        const at = beside(fit, x, y, corner.at, lost === undefined ? 19 : radius + 9);
        if (!anchor || !at) return;
        items.push({ corner, lost, placed: { anchor, x: at[0], y: at[1], radius } });
      });
      const resolved = spreadLabels(
        items.map((it) => it.placed),
        width,
        height,
        4,
      );
      // Pass 1: leader lines and apex dots underneath every circle.
      items.forEach(({ lost }, index) => {
        const item = resolved[index];
        if (!item || lost === undefined) return;
        const { anchor, x: lx, y: ly, radius } = item;
        if (Math.hypot(lx - anchor[0], ly - anchor[1]) > radius + 6) {
          context.beginPath();
          context.moveTo(anchor[0], anchor[1]);
          context.lineTo(lx, ly);
          context.strokeStyle = ground ? "rgb(255 255 255 / 0.65)" : theme.muted;
          context.lineWidth = 1;
          context.stroke();
          context.beginPath();
          context.arc(anchor[0], anchor[1], 3, 0, 2 * Math.PI);
          context.fillStyle = ink;
          context.fill();
        }
      });
      // Pass 2: circles and corner labels on top so text stays crisp.
      items.forEach(({ corner, lost }, index) => {
        const item = resolved[index];
        if (!item) return;
        const { x: lx, y: ly, radius } = item;
        if (lost !== undefined) {
          context.beginPath();
          context.arc(lx, ly, radius, 0, 2 * Math.PI);
          context.fillStyle = lost > 0.02 ? theme.bad : lost < -0.02 ? theme.good : theme.muted;
          context.globalAlpha = 0.92;
          context.fill();
          context.globalAlpha = 1;
          context.fillStyle = theme.surface;
          context.fillText(corner.name, lx, radius > ROOMY ? ly - 6 : ly);
          if (radius > ROOMY) context.fillText(signed(lost, 2), lx, ly + 8);
        } else {
          paintLabel(context, corner.name, lx, ly, ground ? ink : theme.muted, ground !== null);
        }
      });

      // Track map colorbar / delta legend in bottom-left corner.
      if (colour && value && scale && width >= 180 && height >= 160) {
        context.font = '500 10.5px "JetBrains Mono", ui-monospace, monospace';
        const pillBg = ground ? "rgb(0 0 0 / 0.65)" : theme.surface;
        const pillText = ground ? "#fff" : theme.text;
        if (colour === DELTA && laps.length >= 2) {
          const faster = words.tile.faster;
          const slower = words.tile.slower;
          const w1 = context.measureText(faster).width;
          const w2 = context.measureText(slower).width;
          const pw = 10 + 10 + w1 + 12 + 10 + w2 + 10;
          const px = 10;
          const py = height - 30;
          context.fillStyle = pillBg;
          context.globalAlpha = 0.9;
          context.beginPath();
          context.roundRect(px, py, pw, 20, 5);
          context.fill();
          context.globalAlpha = 1;
          context.strokeStyle = ground ? "rgb(255 255 255 / 0.2)" : theme.line;
          context.lineWidth = 1;
          context.stroke();
          context.fillStyle = theme.good;
          context.beginPath();
          context.arc(px + 11, py + 10, 3.5, 0, 2 * Math.PI);
          context.fill();
          context.fillStyle = pillText;
          context.textAlign = "left";
          context.textBaseline = "middle";
          context.fillText(faster, px + 19, py + 10.5);
          const x2 = px + 19 + w1 + 12;
          context.fillStyle = theme.bad;
          context.beginPath();
          context.arc(x2 + 3.5, py + 10, 3.5, 0, 2 * Math.PI);
          context.fill();
          context.fillStyle = pillText;
          context.fillText(slower, x2 + 11, py + 10.5);
        } else if (colour !== DELTA) {
          const barW = 100;
          const padX = 8;
          const pw = barW + padX * 2;
          const px = 10;
          const py = height - 40;
          context.fillStyle = pillBg;
          context.globalAlpha = 0.9;
          context.beginPath();
          context.roundRect(px, py, pw, 30, 5);
          context.fill();
          context.globalAlpha = 1;
          context.strokeStyle = ground ? "rgb(255 255 255 / 0.2)" : theme.line;
          context.lineWidth = 1;
          context.stroke();
          context.fillStyle = pillText;
          context.textBaseline = "top";
          context.textAlign = "left";
          context.fillText(number(scale[0], look.decimals), px + padX, py + 5);
          context.textAlign = "right";
          const maxLabel = [number(scale[1], look.decimals), look.unit].filter(Boolean).join(" ");
          context.fillText(maxLabel, px + pw - padX, py + 5);
          const segs = 24;
          const segW = barW / segs;
          for (let i = 0; i < segs; i++) {
            context.fillStyle = ramp(i / (segs - 1));
            context.fillRect(px + padX + i * segW, py + 19, segW + 0.5, 5);
          }
        }
      }
    },
    [
      x,
      y,
      xs,
      ys,
      laps,
      colour,
      value,
      scale,
      look,
      words.tile.faster,
      words.tile.slower,
      track,
      axis,
      report,
      ground,
      settings.corners,
      settings.follow,
    ],
  );

  const follow = useCallback(() => {
    const fit = placed.current;
    const marks = over.current?.children;
    const place = cursor.get();
    if (!marks) return;
    laps.forEach((_, index) => {
      const mark = marks[index] as HTMLElement | undefined;
      const [east, north] = [xs?.[index], ys?.[index]];
      const at = fit && place !== null && east && north ? spot(fit, east, north, place) : null;
      if (!mark) return;
      mark.hidden = !at;
      if (at) mark.style.transform = `translate(${at[0]}px, ${at[1]}px)`;
    });
    const datumMark = over.current?.querySelector<HTMLElement>(".datum-marker");
    if (datumMark) {
      const refPlace = datum.get();
      const at = fit && refPlace !== null && x && y ? spot(fit, x, y, refPlace) : null;
      datumMark.hidden = !at;
      if (at) datumMark.style.transform = `translate(${at[0]}px, ${at[1]}px)`;
    }
  }, [laps, xs, ys, x, y]);

  // The markers go where the new painting has the track.
  const paintAll = useCallback<Paint>(
    (context, width, height) => {
      paint(context, width, height);
      follow();
    },
    [paint, follow],
  );

  useEffect(() => {
    const soon = () => nextFrame(follow);
    const stops = [
      cursor.subscribe(soon),
      datum.subscribe(soon),
      range.subscribe(() => surface.current?.draw()),
    ];
    return () => {
      for (const stop of stops) stop();
      forget(follow);
    };
  }, [follow]);

  const placeOf = (event: React.MouseEvent): number | null => {
    if (!placed.current || !x || !y) return null;
    const box = event.currentTarget.getBoundingClientRect();
    return nearest(placed.current, x, y, [event.clientX - box.left, event.clientY - box.top]);
  };

  if (own && x === null) {
    return (
      <div className="empty">
        <span>{words.tile.trackMissing}</span>
      </div>
    );
  }
  return (
    <div
      role="presentation"
      className="surface live"
      onPointerMove={(event) => pointAt(placeOf(event))}
      onPointerDown={(event) => event.pointerType !== "mouse" && pointAt(placeOf(event))}
      onClick={() => pin()}
      onDoubleClick={(event) => {
        const place = placeOf(event);
        const corners = track?.corners ?? [];
        const index = corners.findLastIndex((it) => place !== null && it.from <= place);
        const corner = corners[index];
        if (corner && axis === "distance") {
          showPart(corner.from, corners[index + 1]?.from ?? x?.length ?? corner.at);
        }
      }}
    >
      <Surface paint={paintAll} handle={surface}>
        <div ref={over} className="over">
          {laps.map((lap) => (
            <i
              key={lap.colour}
              className="marker"
              style={{ "--colour": `var(--${lapColour(lap.colour)})` } as React.CSSProperties}
              hidden
            />
          ))}
          <i className="datum-marker" hidden />
        </div>
        <Credit {...under} />
      </Surface>
    </div>
  );
}

/** Metres from one point to the next, on average. */
function speedOf(x: Line, y: Line): number {
  let total = 0;
  const every = Math.max(1, Math.floor(x.values.length / 200));
  let count = 0;
  for (let index = every; index < x.values.length; index += every) {
    total += Math.hypot(
      (x.values[index] as number) - (x.values[index - every] as number),
      (y.values[index] as number) - (y.values[index - every] as number),
    );
    count += every;
  }
  return Math.max(1e-3, total / Math.max(1, count));
}

function Subtitle({ settings, configure }: TileProps<MapSettings>) {
  const words = useText();
  const alone = useLaps().length < 2;
  const colour = useColour(settings, alone);
  const look = useLook(colour ?? "speed");
  return (
    <>
      {colour && <span className="quiet">{look.name}</span>}
      <button
        type="button"
        className="button plain toggle"
        aria-pressed={settings.satellite ?? false}
        onClick={() => configure({ satellite: !settings.satellite })}
      >
        {words.tile.satellite}
      </button>
    </>
  );
}

function Options({ settings, configure }: TileProps<MapSettings>) {
  const words = useText();
  const look = useLook(settings.colour ?? "speed");
  const pick = async () => {
    const channel = await chooseChannel(true);
    if (channel) configure({ colour: channel });
  };
  return (
    <>
      <Field label={words.tile.colour} inline>
        <button type="button" className="button" onClick={() => void pick()}>
          {settings.colour ? look.name : text().tile.plain}
        </button>
      </Field>
      {settings.colour && (
        <button
          type="button"
          className="button plain align-start"
          onClick={() => configure({ colour: undefined })}
        >
          {words.tile.plain}
        </button>
      )}
      <Field label={words.tile.cornerCircles} inline>
        <input
          type="checkbox"
          checked={settings.corners ?? false}
          onChange={(event) => configure({ corners: event.target.checked })}
        />
      </Field>
      <Field label={words.tile.follow} inline>
        <input
          type="checkbox"
          checked={settings.follow ?? false}
          onChange={(event) => configure({ follow: event.target.checked })}
        />
      </Field>
    </>
  );
}

export const map = kind<MapSettings>({
  icon: "map",
  settings: { colour: DELTA },
  View: TrackMap,
  Options,
  Subtitle,
  needs: ({ colour }) => ({ channels: ["lap.x", "lap.y", ...(colour ? [colour] : [])] }),
});
