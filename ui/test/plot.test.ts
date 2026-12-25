import { expect, test } from "vitest";
import { columnOf, latOf, levelFor, lonOf, paintGround, rowOf } from "../src/plot/ground.ts";
import { Line, parseLines } from "../src/plot/line.ts";
import { fitRoute, nearest, project, spot, spreadLabels } from "../src/plot/route.ts";
import { niceRange, niceStep, niceTimeStep, placesOf, ticks } from "../src/plot/scale.ts";

const line = (step: number, ...values: number[]) => new Line(step, new Float32Array(values));

test("reads what the service sends", () => {
  const bytes = new ArrayBuffer(16 + 8 + 8);
  const view = new DataView(bytes);
  view.setFloat64(0, 0.5, true);
  view.setUint32(8, 2, true);
  view.setUint32(12, 2, true);
  view.setUint32(20, 1, true); // only the second one is there
  view.setFloat32(24, 3, true);
  view.setFloat32(28, 4, true);
  const [none, there] = parseLines(bytes);
  expect(none).toBeNull();
  expect([there?.at(0.25), there?.length]).toEqual([3.5, 0.5]);
});

test("a line has holes and ends", () => {
  const it = line(2, 0, 10, Number.NaN, 30);
  expect([it.at(1), it.at(2), it.at(3), it.at(5), it.at(9)]).toEqual([5, 10, 10, null, null]);
  expect([it.near(5.2), it.near(4)]).toEqual([30, null]);
  expect([it.min, it.max]).toEqual([0, 30]);
});

test("the extent of a long line is the same with and without blocks", () => {
  const values = Float32Array.from({ length: 1000 }, (_, it) => Math.sin(it * 1.7) * it);
  const long = new Line(1, values);
  const out: [number, number] = [0, 0];
  for (const [from, to] of [
    [0, 1000],
    [3, 700],
    [64, 128],
    [130, 140],
  ] as const) {
    long.extent(from, to, out);
    const part = values.slice(from, to);
    expect(out).toEqual([Math.min(...part), Math.max(...part)]);
  }
});

test("scales are round", () => {
  expect([niceStep(100, 5), niceStep(7, 5), niceStep(0, 5)]).toEqual([20, 2, 1]);
  expect(ticks(0.5, 3, 1)).toEqual([1, 2, 3]);
  const [low, high] = niceRange(3, 97);
  expect(low <= 3 && high >= 97).toBe(true);
  expect(niceRange(5, 5)).toEqual([4, 6]);
  expect(niceRange(Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY)).toEqual([0, 1]);
});

const x = line(100, 0, 1000, 1000, 0);
const y = line(100, 0, 0, 500, 500);

test("a route fits into its area, with north up", () => {
  const fit = fitRoute(x, y, 400, 400, 20);
  const [left, bottom] = spot(fit, x, y, 0) ?? [];
  const [right, top] = spot(fit, x, y, 200) ?? [];
  expect([left, right]).toEqual([20, 380]);
  expect((bottom ?? 0) > (top ?? 0)).toBe(true);
  expect(nearest(fit, x, y, project(fit, 1000, 500))).toBe(200);
  // Only the part between 100 and 200 metres.
  const part = fitRoute(x, y, 400, 400, 20, [100, 200]);
  expect(part.scale).toBeGreaterThan(fit.scale);
  expect(spot(part, x, y, 150)).toEqual([200, 200]);
});

test("images of a map are where they belong", () => {
  // The same as in `imagery.rs`.
  expect(Math.floor(columnOf(3.1636, 18))).toBe(133375);
  expect(Math.floor(rowOf(46.8625, 18))).toBe(92349);
  expect(latOf(rowOf(46.86, 12), 12)).toBeCloseTo(46.86, 9);
  expect(lonOf(columnOf(3.16, 12), 12)).toBeCloseTo(3.16, 9);
  expect(levelFor(100, 46, 19)).toBe(19);
  expect(levelFor(0.2, 46, 19)).toBeLessThan(levelFor(0.4, 46, 19));
});

test("images cover the area without gaps, and coarser ones stand in", () => {
  const painted: number[][] = [];
  const context = {
    getTransform: () => ({ a: 2 }),
    drawImage: (_: unknown, ...numbers: number[]) => painted.push(numbers),
  } as unknown as CanvasRenderingContext2D;
  const fit = fitRoute(x, y, 400, 300, 20);
  const needed: number[] = [];
  const image = { width: 256 } as ImageBitmap;
  paintGround(context, fit, [46.86, 3.16], 19, 400, 300, ({ z }, need) => {
    if (need) needed.push(z);
    return need ? undefined : image;
  });
  expect(painted.length).toBe(needed.length);
  // Half of the length of the image one level up.
  expect(painted.every((it) => it[2] === 128 && it[3] === 128)).toBe(true);
  const covered = painted.reduce((sum, it) => {
    const [l, t, w, h] = it.slice(4) as [number, number, number, number];
    const wide = Math.min(400, l + w) - Math.max(0, l);
    return sum + wide * (Math.min(300, t + h) - Math.max(0, t));
  }, 0);
  expect(covered).toBeCloseTo(400 * 300, 3);
});

test("steps of time are round on a clock", () => {
  expect(niceTimeStep(14141, 6)).toBe(3600);
  expect([niceTimeStep(100, 6), niceTimeStep(3, 6), niceTimeStep(90_000, 6)]).toEqual([
    30, 0.5, 18_000,
  ]);
  expect([2.5, -0.30000000000000004, 200, 1e-7, 0.025].map(placesOf)).toEqual([1, 1, 0, 0, 3]);
});

test("overlapping labels spread apart and stay inside bounds", () => {
  const pad = 4;
  const placed = spreadLabels(
    [
      { anchor: [50, 50], x: 50, y: 50, radius: 18 },
      { anchor: [52, 51], x: 52, y: 51, radius: 16 },
      { anchor: [50, 50], x: 50, y: 50, radius: 14 },
    ],
    240,
    240,
    pad,
  );
  expect(placed).toHaveLength(3);
  for (const item of placed) {
    expect(Number.isFinite(item.x)).toBe(true);
    expect(Number.isFinite(item.y)).toBe(true);
    expect(item.x).toBeGreaterThanOrEqual(item.radius + pad - 1e-6);
    expect(item.x).toBeLessThanOrEqual(240 - item.radius - pad + 1e-6);
    expect(item.y).toBeGreaterThanOrEqual(item.radius + pad - 1e-6);
    expect(item.y).toBeLessThanOrEqual(240 - item.radius - pad + 1e-6);
  }
  for (let i = 0; i < placed.length; i++) {
    for (let j = i + 1; j < placed.length; j++) {
      const a = placed[i];
      const b = placed[j];
      if (!a || !b) continue;
      const dist = Math.hypot(b.x - a.x, b.y - a.y);
      expect(dist).toBeGreaterThanOrEqual(a.radius + b.radius + pad - 1);
    }
  }
});
