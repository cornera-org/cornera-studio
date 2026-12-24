import type { Fit } from "./route.ts";

/** One image of a map: the usual squares in web Mercator. */
export interface Square {
  z: number;
  x: number;
  y: number;
}

export type Place = [lat: number, lon: number];

const RADIANS = Math.PI / 180;
/** In metres, as the service has it. */
const DEGREE = 6_371_000 * RADIANS;
/** The width of an image when it is as sharp as the screen. */
const SIZE = 256;
/** How many levels up to look for something to show in the meantime. */
const COARSER = 5;

/** The level whose images are as sharp as the screen, or a little less. */
export function levelFor(pixelsPerMetre: number, lat: number, finest: number): number {
  const around = 360 * DEGREE * Math.cos(lat * RADIANS);
  const level = Math.ceil(Math.log2((around * pixelsPerMetre) / SIZE) - 0.3);
  return Math.max(0, Math.min(finest, level));
}

export function columnOf(lon: number, level: number): number {
  return ((lon + 180) / 360) * 2 ** level;
}

export function rowOf(lat: number, level: number): number {
  return ((1 - Math.asinh(Math.tan(lat * RADIANS)) / Math.PI) / 2) * 2 ** level;
}

export function lonOf(column: number, level: number): number {
  return (column / 2 ** level) * 360 - 180;
}

export function latOf(row: number, level: number): number {
  return Math.atan(Math.sinh(Math.PI * (1 - (2 * row) / 2 ** level))) / RADIANS;
}

/**
 * Paints the images under a route. `find` has the ones that are there; with
 * `need` it gets the others, the last one that it was asked for first.
 */
export function paintGround(
  context: CanvasRenderingContext2D,
  fit: Fit,
  origin: Place,
  finest: number,
  width: number,
  height: number,
  find: (square: Square, need: boolean) => ImageBitmap | null | undefined,
) {
  const [lat, lon] = origin;
  const north = DEGREE * fit.scale;
  const east = north * Math.cos(lat * RADIANS);
  const sharp = context.getTransform().a || 1;
  const z = levelFor(fit.scale * sharp, lat, finest);
  // Whole pixels, or there are gaps between the images.
  const whole = (it: number) => Math.round(it * sharp) / sharp;
  const left = (column: number) => whole(fit.x + (lonOf(column, z) - lon) * east);
  const top = (row: number) => whole(fit.y - (latOf(row, z) - lat) * north);

  const last = 2 ** z - 1;
  const inside = (it: number) => Math.max(0, Math.min(last, Math.floor(it)));
  const columns = [-fit.x, width - fit.x].map((it) => inside(columnOf(lon + it / east, z)));
  const rows = [fit.y, fit.y - height].map((it) => inside(rowOf(lat + it / north, z)));
  const [x0, x1] = columns as [number, number];
  const [y0, y1] = rows as [number, number];

  const squares: Square[] = [];
  for (let x = x0; x <= x1; x++) for (let y = y0; y <= y1; y++) squares.push({ z, x, y });
  // The ones in the middle come last, which makes them the first to get.
  const away = (it: Square) => Math.hypot(it.x - (x0 + x1) / 2, it.y - (y0 + y1) / 2);
  squares.sort((a, b) => away(b) - away(a));

  for (const { x, y } of squares) {
    for (let up = 0; up <= Math.min(COARSER, z); up++) {
      const image = find({ z: z - up, x: x >> up, y: y >> up }, up === 0);
      if (!image) continue;
      const part = image.width / 2 ** up;
      const inner = 2 ** up - 1;
      const [l, t] = [left(x), top(y)];
      const [w, h] = [left(x + 1) - l, top(y + 1) - t];
      context.drawImage(image, (x & inner) * part, (y & inner) * part, part, part, l, t, w, h);
      break;
    }
  }
}
