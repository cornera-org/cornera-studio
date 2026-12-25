import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { hasOverlay, typing } from "../commands.ts";
import { kilometres, metres } from "../i18n/format.ts";
import { askSure } from "../parts/ask.tsx";
import { NumberInput, TextInput } from "../parts/fields.tsx";
import { Icon } from "../parts/icons.tsx";
import { colours, FONT } from "../plot/colours.ts";
import { type Place, paintGround } from "../plot/ground.ts";
import { Line } from "../plot/line.ts";
import {
  beside,
  type Fit,
  fitRoute,
  nearest,
  type PlacedLabel,
  spot,
  spreadLabels,
} from "../plot/route.ts";
import { type Paint, Surface, type SurfaceHandle } from "../plot/surface.tsx";
import { imageOf } from "../service/images.ts";
import type { Track } from "../service/types.ts";
import {
  deleteTrack,
  moveFinish,
  saveSettings,
  saveTrack,
  text,
  useStudio,
  useText,
} from "../state/studio.ts";
import { Credit, dim, OUTLINE, paintLabel, useGround } from "../tiles/ground.tsx";

const EARTH = 6_371_000;

/** The line of a track in metres, with a point for each step along it. */
export function trackLines(track: Track): { x: Line; y: Line } {
  const radians = Math.PI / 180;
  const [lat0, lon0] = track.line[0] ?? [0, 0];
  const east = EARTH * radians * Math.cos(lat0 * radians);
  const north = EARTH * radians;
  const points = [...track.line, [lat0, lon0] as [number, number]].map(
    ([lat, lon]) => [(lon - lon0) * east, (lat - lat0) * north] as const,
  );
  let length = 0;
  points.forEach((point, index) => {
    const before = points[index - 1];
    if (before) length += Math.hypot(point[0] - before[0], point[1] - before[1]);
  });
  // The points are as far from each other as good as always.
  const step = length / Math.max(1, points.length - 1);
  return {
    x: new Line(
      step,
      Float32Array.from(points, (it) => it[0]),
    ),
    y: new Line(
      step,
      Float32Array.from(points, (it) => it[1]),
    ),
  };
}

function Editor({ track }: { track: Track }) {
  const words = useText();
  const { x, y } = useMemo(() => trackLines(track), [track]);
  const [at, setAt] = useState<number | null>(null);
  const placed = useRef<Fit | null>(null);
  const surface = useRef<SurfaceHandle>(null);
  const satellite = useStudio((state) => state.settings.satellite);
  const under = useGround(track.line[0] as Place | undefined, satellite, surface);
  const { ground } = under;
  const change = (part: Partial<Track>) => void saveTrack({ ...track, ...part });

  useEffect(() => {
    const onTrackKey = (event: KeyboardEvent) => {
      if (hasOverlay() || typing(event.target)) return;
      if (event.key === "Escape") setAt(null);
    };
    window.addEventListener("keydown", onTrackKey);
    return () => window.removeEventListener("keydown", onTrackKey);
  }, []);

  const paint = useCallback<Paint>(
    (context, width, height) => {
      const theme = colours.get();
      const fit = fitRoute(x, y, width, height, 40);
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
      context.beginPath();
      for (let index = 0; index < x.values.length; index++) {
        const point = spot(fit, x, y, index * x.step);
        if (point) context.lineTo(...point);
      }
      context.strokeStyle = ground ? OUTLINE : theme.line;
      context.lineWidth = ground ? 5 : 12;
      context.stroke();
      context.strokeStyle = ground ? ink : theme.muted;
      context.lineWidth = 2;
      context.stroke();
      context.font = FONT;
      context.textAlign = "center";
      context.textBaseline = "middle";
      const dot = (place: number, colour: string, size: number) => {
        const point = spot(fit, x, y, place);
        if (!point) return;
        context.beginPath();
        context.arc(...point, size, 0, 2 * Math.PI);
        context.fillStyle = colour;
        context.fill();
      };
      const cornerLabels: { name: string; placed: PlacedLabel }[] = [];
      for (const corner of track.corners) {
        dot(corner.at, theme.accent, 5);
        const anchor = spot(fit, x, y, corner.at);
        const label = beside(fit, x, y, corner.at, 20);
        if (anchor && label) {
          cornerLabels.push({
            name: corner.name,
            placed: { anchor, x: label[0], y: label[1], radius: 13 },
          });
        }
      }
      const placedLabels = spreadLabels(
        cornerLabels.map((it) => it.placed),
        width,
        height,
        4,
      );
      cornerLabels.forEach((it, index) => {
        const pos = placedLabels[index];
        if (pos) paintLabel(context, it.name, pos.x, pos.y, ink, ground !== null);
      });
      track.sectors.forEach((sector, index) => {
        dot(sector, theme["lap-1"], 5);
        const label = beside(fit, x, y, sector, -20);
        if (label) paintLabel(context, `S${index + 1}`, ...label, theme["lap-1"], ground !== null);
      });
      dot(0, ink, 7);
      if (at !== null) dot(at, theme.good, 6);
    },
    [x, y, track, at, ground],
  );

  const ends = (index: number) => track.corners[index + 1]?.from ?? x.length;
  const addCorner = () => {
    if (at === null) return;
    const corners = [...track.corners, { name: `T${track.corners.length + 1}`, from: at, at }];
    corners.sort((a, b) => a.at - b.at);
    change({ corners: border(corners) });
  };
  const addSector = () => {
    if (at !== null) change({ sectors: [...track.sectors, at].sort((a, b) => a - b) });
  };
  return (
    <section className="panel">
      <div className="row">
        <TextInput
          value={track.name}
          aria-label={words.common.name}
          placeholder={words.tracks.unnamed}
          onCommit={(name) => change({ name: name.trim() })}
        />
        <span className="quiet" style={{ whiteSpace: "nowrap" }}>
          {words.tracks.length} <b className="figure">{metres(x.length)}</b>
        </span>
        <button
          type="button"
          className="button bad"
          onClick={async () => {
            const { tracks, common } = text();
            if (await askSure(tracks.delete, tracks.deleteAsk, common.delete)) {
              await deleteTrack(track.id);
            }
          }}
        >
          {words.common.delete}
        </button>
      </div>
      <div className="trackedit">
        <div
          role="presentation"
          className="plotbox"
          onPointerDown={(event) => {
            const box = event.currentTarget.getBoundingClientRect();
            const point: [number, number] = [event.clientX - box.left, event.clientY - box.top];
            if (placed.current) setAt(nearest(placed.current, x, y, point));
          }}
        >
          <Surface paint={paint} handle={surface}>
            <Credit {...under} />
          </Surface>
        </div>
        <div className="row">
          {at === null ? (
            <span className="quiet">{words.tracks.pickHint}</span>
          ) : (
            <span className="figure" style={{ width: 80 }}>
              {metres(at)}
            </span>
          )}
          <button type="button" className="button" disabled={at === null} onClick={addCorner}>
            <Icon name="plus" size={14} /> {words.tracks.addCorner}
          </button>
          <button type="button" className="button" disabled={at === null} onClick={addSector}>
            <Icon name="plus" size={14} /> {words.tracks.addSector}
          </button>
          <button
            type="button"
            className="button"
            disabled={at === null}
            title={words.tracks.finishHint}
            onClick={async () => {
              if (at === null) return;
              await moveFinish(track.id, at);
              setAt(null);
            }}
          >
            {words.tracks.finish}
          </button>
          <span className="grow" />
          <button
            type="button"
            className="button plain toggle"
            aria-pressed={satellite}
            title={`${words.tile.satellite} (S)`}
            onClick={() => saveSettings({ satellite: !satellite })}
          >
            {words.tile.satellite}
          </button>
        </div>
        <div className="places">
          <span className="label">{words.tracks.corners}</span>
          <table>
            <tbody>
              {track.corners.map((corner, index) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: names change while people type
                <tr key={index} className="clickable" onClick={() => setAt(corner.at)}>
                  <td>
                    <TextInput
                      value={corner.name}
                      aria-label={words.tile.corner}
                      onCommit={(name) =>
                        change({
                          corners: track.corners.map((it) =>
                            it === corner ? { ...it, name } : it,
                          ),
                        })
                      }
                    />
                  </td>
                  <td className="figure">{metres(corner.at)}</td>
                  <td className="figure quiet">
                    {metres(corner.from)} – {metres(ends(index))}
                  </td>
                  <td style={{ width: 30 }}>
                    <button
                      type="button"
                      className="button plain"
                      aria-label={words.common.delete}
                      onClick={(event) => {
                        event.stopPropagation();
                        change({ corners: border(track.corners.filter((it) => it !== corner)) });
                      }}
                    >
                      <Icon name="close" size={14} />
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <span className="label" style={{ display: "block", marginTop: 14 }}>
            {words.tracks.sectors}
          </span>
          <table>
            <tbody>
              {track.sectors.map((sector, index) => (
                // biome-ignore lint/suspicious/noArrayIndexKey: sectors are their numbers
                <tr key={index} className="clickable" onClick={() => setAt(sector)}>
                  <td>S{index + 1}</td>
                  <td>
                    <NumberInput
                      value={Math.round(sector)}
                      aria-label={`S${index + 1}`}
                      onCommit={(place) => {
                        if (place === undefined || place <= 0 || place >= x.length) return;
                        const sectors = track.sectors.with(index, place);
                        change({ sectors: sectors.sort((a, b) => a - b) });
                      }}
                    />
                  </td>
                  <td style={{ width: 30 }}>
                    <button
                      type="button"
                      className="button plain"
                      aria-label={words.common.delete}
                      onClick={(event) => {
                        event.stopPropagation();
                        change({ sectors: track.sectors.filter((_, it) => it !== index) });
                      }}
                    >
                      <Icon name="close" size={14} />
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
    </section>
  );
}

/** Corners are the whole lap together: each one begins between it and the one
 * before, where it is not clear where. */
export function border(corners: Track["corners"]): Track["corners"] {
  return corners.map((it, index) => {
    const before = corners[index - 1];
    if (!before) return { ...it, from: 0 };
    const fits = it.from > before.at && it.from < it.at;
    return fits ? it : { ...it, from: (before.at + it.at) / 2 };
  });
}

export function TracksScreen() {
  const words = useText();
  const byId = useStudio((state) => state.tracks);
  const current = useStudio((state) =>
    state.session ? state.sessions[state.session]?.track : undefined,
  );
  const [chosen, setChosen] = useState<string | null>(null);
  const tracks = Object.values(byId).sort((a, b) => a.name.localeCompare(b.name));
  const track = byId[chosen ?? current ?? ""] ?? tracks[0];
  if (!track) {
    return (
      <div className="empty">
        <span>{words.tracks.empty}</span>
      </div>
    );
  }
  return (
    <div className="pair">
      <aside className="panel">
        <div className="list">
          {tracks.map((it) => (
            <button
              key={it.id}
              type="button"
              aria-current={it === track}
              onClick={() => setChosen(it.id)}
            >
              {it.name || words.tracks.unnamed}
              <small>{kilometres(trackLength(it))}</small>
            </button>
          ))}
        </div>
      </aside>
      <Editor key={track.id} track={track} />
    </div>
  );
}

const lengths = new WeakMap<Track, number>();

function trackLength(track: Track): number {
  const known = lengths.get(track) ?? trackLines(track).x.length;
  lengths.set(track, known);
  return known;
}
