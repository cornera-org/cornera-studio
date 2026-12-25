import { expect, test } from "vitest";
import { Line } from "../src/plot/line.ts";
import { border, trackLines } from "../src/screens/tracks.tsx";
import { difference } from "../src/service/lines.ts";
import type { SessionDetail, SessionInfo } from "../src/service/types.ts";
import { bestLap, record, rivals, theoreticalBest } from "../src/state/laps.ts";
import { arrived } from "../src/state/studio.ts";
import { countBins } from "../src/tiles/plots.tsx";

const line = (step: number, ...values: number[]) => new Line(step, new Float32Array(values));

test("the difference is the same over distance and time", () => {
  // 10 m/s against 20 m/s, over 40 m.
  const reference = line(10, 0, 0.5, 1, 1.5, 2);
  const times = line(10, 0, 1, 2, 3, 4);
  expect([...difference(times, reference, "distance").values]).toEqual([0, 0.5, 1, 1.5, 2]);
  const places = line(1, 0, 10, 20, 30, 40);
  expect([...difference(places, reference, "time").values]).toEqual([0, 0.5, 1, 1.5, 2]);
});

test("the best lap and the best sectors", () => {
  const lap = (number: number, start: number, end: number, sectors: number[]) => ({
    number,
    start,
    end,
    sectors,
  });
  const detail = {
    laps: [lap(1, 0, 60, [30, 30]), lap(2, 60, 118, [31, 27]), lap(3, 118, 180, [29, 33])],
  } as unknown as SessionDetail;
  expect(bestLap(detail)).toBe(2);
  expect(theoreticalBest([detail, undefined])).toEqual({ sectors: [29, 27], total: 56 });
  expect([bestLap(undefined), theoreticalBest([]).total]).toEqual([null, null]);
});

test("a game does not beat the real thing", () => {
  const session = (id: string, simulated: boolean, laps: number[], track = "spa") =>
    ({ id, simulated, laps, track }) as unknown as SessionInfo;
  const sessions = [
    session("game", true, [130, 129]),
    session("slow", false, [150]),
    session("fast", false, [145, 141]),
    session("none", false, []),
    session("elsewhere", false, [60], "monza"),
  ];
  expect(record(sessions.slice(0, 4))).toBe(141);
  expect(record(sessions.slice(0, 1))).toBeNull();
  expect(rivals(sessions, "spa").map((it) => it.id)).toEqual(["fast", "slow", "game"]);
});

test("corners share the lap", () => {
  const corners = [
    { name: "T1", from: 50, at: 100 },
    { name: "New", from: 300, at: 300 },
    { name: "T2", from: 200, at: 400 },
  ];
  expect(border(corners).map((it) => it.from)).toEqual([0, 200, 350]);
});

test("a track is as long as it is", () => {
  const corners = [
    [46, 3],
    [46.001, 3],
    [46.001, 3.001],
    [46, 3.001],
  ] as [number, number][];
  const { x } = trackLines({ line: corners } as unknown as Parameters<typeof trackLines>[0]);
  expect(x.length).toBeCloseTo(2 * 111.2 + 2 * 77.2, 0);
});

test("shares of a histogram", () => {
  const speed = line(1, 5, 15, 15, 25, Number.NaN);
  expect(countBins(speed, null, 0, 10, 3)).toEqual([25, 50, 25]);
  const condition = line(1, 0, 1, 1, 0, 1);
  expect(countBins(speed, condition, 0, 10, 3)).toEqual([0, 100, 0]);
});

test("a time of day without a zone is shown as it is", () => {
  const created = Date.UTC(2026, 9, 14, 10, 53) / 1000;
  const [local, exact] = [true, false].map((local_time) => {
    const it = { id: "a", created, local_time } as SessionInfo;
    return new Date((arrived([it]).a?.created ?? 0) * 1000);
  });
  expect(local?.getHours()).toBe(10);
  expect(exact?.getTime()).toBe(created * 1000);
});
