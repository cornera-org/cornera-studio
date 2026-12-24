import type { Line } from "./line.ts";

export interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
  /** The part of the axis across it. */
  from: number;
  to: number;
  /** The values from bottom to top. */
  low: number;
  high: number;
}

const extent: [number, number] = [0, 0];

/**
 * Adds a line to the path of a canvas, with as many points as there are pixels.
 * Where several values share a pixel, the lowest and the highest one count, so
 * that no peak is lost.
 */
export function trace(path: CanvasRenderingContext2D, line: Line, area: Area) {
  const { values, step } = line;
  const across = area.width / (area.to - area.from);
  const up = area.height / (area.high - area.low);
  const bottom = area.y + area.height;
  const first = Math.max(0, Math.floor(area.from / step));
  const last = Math.min(values.length - 1, Math.ceil(area.to / step));
  const perPixel = 1 / (step * across);
  let pen = false;
  if (perPixel <= 2) {
    for (let index = first; index <= last; index++) {
      const value = values[index] as number;
      if (Number.isNaN(value)) {
        pen = false;
        continue;
      }
      const x = area.x + (index * step - area.from) * across;
      const y = bottom - (value - area.low) * up;
      if (pen) path.lineTo(x, y);
      else path.moveTo(x, y);
      pen = true;
    }
    return;
  }
  const start = Math.max(0, Math.floor((first * step - area.from) * across));
  const end = Math.min(area.width, Math.ceil((last * step - area.from) * across));
  for (let pixel = start; pixel < end; pixel++) {
    // On whole points of the line, so that panning does not make it flicker.
    const from = Math.floor((area.from + pixel / across) / step);
    const to = Math.floor((area.from + (pixel + 1) / across) / step);
    line.extent(from, Math.max(to, from + 1), extent);
    const [low, high] = extent;
    if (low > high) {
      pen = false;
      continue;
    }
    const x = area.x + pixel + 0.5;
    const top = bottom - (high - area.low) * up;
    if (pen) path.lineTo(x, top);
    else path.moveTo(x, top);
    if (high > low) path.lineTo(x, bottom - (low - area.low) * up);
    pen = true;
  }
}

/** Closes a path that `trace` made down to a value, to fill it. */
export function fillTo(path: CanvasRenderingContext2D, line: Line, area: Area, value: number) {
  const across = area.width / (area.to - area.from);
  const level = Math.max(area.low, Math.min(area.high, value));
  const y = area.y + area.height - ((level - area.low) * area.height) / (area.high - area.low);
  path.lineTo(area.x + (Math.min(area.to, line.length) - area.from) * across, y);
  path.lineTo(area.x + Math.max(0, -area.from) * across, y);
  path.closePath();
}
