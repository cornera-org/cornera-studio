import { useCallback, useEffect, useMemo, useRef } from "react";
import { signed } from "../i18n/format.ts";
import { Field } from "../parts/fields.tsx";
import { colours, FONT, lapColour, ramp } from "../plot/colours.ts";
import { forget, nextFrame } from "../plot/frame.ts";
import { paintGround } from "../plot/ground.ts";
import type { Line } from "../plot/line.ts";
import { beside, type Fit, fitRoute, nearest, spot } from "../plot/route.ts";
import { niceRange } from "../plot/scale.ts";
import { type Paint, Surface, type SurfaceHandle } from "../plot/surface.tsx";
import { imageOf } from "../service/images.ts";
import { DELTA } from "../service/lines.ts";
import { pin, pointAt, showPart } from "../state/moves.ts";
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
      track.corners.forEach((corner, index) => {
        const lost = report?.[index]?.lost;
        const radius = lost === undefined ? 0 : 13 + 15 * Math.sqrt(Math.abs(lost) / worst);
        const at = beside(fit, x, y, corner.at, radius ? radius + 9 : 19);
        if (!at) return;
        if (lost !== undefined) {
          context.beginPath();
          context.arc(at[0], at[1], radius, 0, 2 * Math.PI);
          context.fillStyle = lost > 0.02 ? theme.bad : lost < -0.02 ? theme.good : theme.muted;
          context.globalAlpha = 0.92;
          context.fill();
          context.globalAlpha = 1;
          context.fillStyle = theme.surface;
          context.fillText(corner.name, at[0], radius > ROOMY ? at[1] - 6 : at[1]);
          if (radius > ROOMY) context.fillText(signed(lost, 2), at[0], at[1] + 8);
        } else {
          paintLabel(
            context,
            corner.name,
            at[0],
            at[1],
            ground ? ink : theme.muted,
            ground !== null,
          );
        }
      });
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
  }, [laps, xs, ys]);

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
    const stops = [cursor.subscribe(soon), range.subscribe(() => surface.current?.draw())];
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
          className="button plain"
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
