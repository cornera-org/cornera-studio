import type { Line } from "./line.ts";

/** Fits places in metres into an area, with north up. */
export interface Fit {
  scale: number;
  x: number;
  y: number;
}

/** Closer than this many metres there is nothing to see. */
const CLOSEST = 50;

/** All of the way, or a part of it. */
export function fitRoute(
  x: Line,
  y: Line,
  width: number,
  height: number,
  margin: number,
  part?: readonly [number, number] | null,
): Fit {
  const ends = (line: Line): [number, number] => {
    const all: [number, number] = [line.min, line.max];
    if (!part) return all;
    const some: [number, number] = [0, 0];
    line.extent(Math.floor(part[0] / line.step), Math.ceil(part[1] / line.step) + 1, some);
    return some[0] <= some[1] ? some : all;
  };
  const [left, right] = ends(x);
  const [bottom, top] = ends(y);
  const [w, h] = [Math.max(CLOSEST, right - left), Math.max(CLOSEST, top - bottom)];
  const scale = Math.max(1e-6, Math.min((width - 2 * margin) / w, (height - 2 * margin) / h));
  return {
    scale,
    x: width / 2 - ((left + right) / 2) * scale,
    y: height / 2 + ((bottom + top) / 2) * scale,
  };
}

export function project(fit: Fit, x: number, y: number): [number, number] {
  return [fit.x + x * fit.scale, fit.y - y * fit.scale];
}

/** Where a place along the lap is on the screen. */
export function spot(fit: Fit, x: Line, y: Line, place: number): [number, number] | null {
  const [east, north] = [x.at(place), y.at(place)];
  return east === null || north === null ? null : project(fit, east, north);
}

/** The place along the lap that is nearest to a point on the screen. */
export function nearest(fit: Fit, x: Line, y: Line, point: [number, number]): number {
  let best = Number.POSITIVE_INFINITY;
  let found = 0;
  const every = Math.max(1, Math.floor(x.values.length / 4000));
  for (let index = 0; index < x.values.length; index += every) {
    const [px, py] = project(fit, x.values[index] as number, y.values[index] as number);
    const off = (px - point[0]) ** 2 + (py - point[1]) ** 2;
    if (off < best) {
      best = off;
      found = index;
    }
  }
  return found * x.step;
}

/** A point beside the way, away from the middle of the track. */
export function beside(
  fit: Fit,
  x: Line,
  y: Line,
  place: number,
  away: number,
): [number, number] | null {
  const here = spot(fit, x, y, place);
  const reach = 25;
  const before = spot(fit, x, y, Math.max(0, place - reach));
  const after = spot(fit, x, y, Math.min(x.length, place + reach));
  if (!here || !before || !after) return null;
  // The middle of the bend lies inside of it.
  const [ix, iy] = [(before[0] + after[0]) / 2 - here[0], (before[1] + after[1]) / 2 - here[1]];
  const size = Math.hypot(ix, iy);
  if (size > 0.4) return [here[0] - (ix / size) * away, here[1] - (iy / size) * away];
  const [dx, dy] = [after[0] - before[0], after[1] - before[1]];
  const length = Math.hypot(dx, dy) || 1;
  return [here[0] + (dy / length) * away, here[1] - (dx / length) * away];
}

export interface PlacedLabel {
  anchor: [number, number];
  x: number;
  y: number;
  radius: number;
}

/** Separates overlapping map labels/circles deterministically while keeping them
 * near their ideal position and inside the canvas bounds. */
export function spreadLabels(
  items: PlacedLabel[],
  width: number,
  height: number,
  pad = 4,
  iterations = 40,
): PlacedLabel[] {
  const placed = items.map((it) => ({ ...it }));
  const origins = items.map((it) => [it.x, it.y] as const);
  for (let step = 0; step < iterations; step++) {
    // Pull gently toward ideal position first, then enforce separation and bounds last.
    if (step < iterations - 4) {
      for (let i = 0; i < placed.length; i++) {
        const item = placed[i] as PlacedLabel;
        const [ox, oy] = origins[i] as readonly [number, number];
        item.x += (ox - item.x) * 0.08;
        item.y += (oy - item.y) * 0.08;
      }
    }
    for (let i = 0; i < placed.length; i++) {
      const a = placed[i] as PlacedLabel;
      for (let j = i + 1; j < placed.length; j++) {
        const b = placed[j] as PlacedLabel;
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let dist = Math.hypot(dx, dy);
        const minDist = a.radius + b.radius + pad;
        if (dist < minDist) {
          if (dist < 0.01) {
            const angle = (i + j) * 2.39996;
            dx = Math.cos(angle);
            dy = Math.sin(angle);
            dist = 1;
          }
          const push = (minDist - dist) * 0.55;
          const [ux, uy] = [dx / dist, dy / dist];
          a.x -= ux * push;
          a.y -= uy * push;
          b.x += ux * push;
          b.y += uy * push;
        }
      }
    }
    for (const item of placed) {
      const margin = item.radius + pad;
      if (width > margin * 2) item.x = Math.max(margin, Math.min(width - margin, item.x));
      if (height > margin * 2) item.y = Math.max(margin, Math.min(height - margin, item.y));
    }
  }
  return placed;
}
