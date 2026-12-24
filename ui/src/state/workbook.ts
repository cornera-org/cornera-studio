import type { Dictionary } from "../i18n/en.ts";
import { type Node, split, tile } from "../layout/tree.ts";

export interface Sheet {
  id: string;
  name: string;
  /** Nothing yet in a new one. */
  layout: Node | null;
}

export interface Workbook {
  id: string;
  name: string;
  sheets: Sheet[];
}

export interface Pane {
  channels: string[];
  /** Compared with the other panes. */
  height: number;
  min?: number;
  max?: number;
  fill?: boolean;
}

const pane = (channel: string, height = 1, more: Partial<Pane> = {}): Pane => ({
  channels: [channel],
  height,
  ...more,
});

const traces = (...panes: Pane[]) => tile("traces", { panes });
const DELTA = pane("lap.delta", 0.8, { fill: true });

/** The worksheets that everybody begins with. Panes of channels that a session
 * does not have stay out of sight. */
export function defaultWorkbook(text: Dictionary): Workbook {
  const names = text.sheets;
  return {
    id: "main",
    name: text.workbook.main,
    sheets: [
      {
        id: "overview",
        name: names.overview,
        layout: split(
          "row",
          [split("column", [tile("map", { colour: "speed" }), 2], [tile("sectors"), 1]), 1],
          [
            split(
              "column",
              [tile("values", { channels: ["speed", "rpm", "gear", "lean"] }), 0.32],
              [
                tile("traces", {
                  panes: [pane("speed", 1.6), pane("lap.delta", 0.7, { fill: true })],
                  others: true,
                }),
                1.6,
              ],
              [tile("laps"), 1],
            ),
            1.35,
          ],
        ),
      },
      {
        id: "compare",
        name: names.compare,
        layout: split(
          "row",
          [
            traces(
              pane("speed", 1.7),
              pane("throttle", 0.9, { fill: true }),
              pane("brake", 0.9, { fill: true }),
              pane("brake_pedal", 0.9, { fill: true }),
              pane("lean"),
              pane("rpm", 0.9),
              pane("gear", 0.5),
              DELTA,
            ),
            2.2,
          ],
          [split("column", [tile("map", { colour: "lap.delta" }), 1.2], [tile("sectors"), 1]), 1],
        ),
      },
      {
        id: "corners",
        name: names.corners,
        layout: split(
          "column",
          [tile("summary"), 0.22],
          [
            split(
              "row",
              [
                split(
                  "column",
                  [tile("map", { colour: "lap.delta", corners: true }), 1.7],
                  [traces(pane("speed", 1.2), DELTA), 1],
                ),
                1,
              ],
              [tile("corners"), 1.1],
            ),
            1.5,
          ],
        ),
      },
      {
        id: "braking",
        name: names.braking,
        layout: split(
          "row",
          [
            traces(
              pane("speed", 1.5),
              pane("brake", 1, { fill: true }),
              pane("brake_pedal", 1, { fill: true }),
              pane("math.long_g"),
              pane("fork_travel"),
              DELTA,
            ),
            2,
          ],
          [
            split(
              "column",
              [tile("map", { colour: "math.long_g" }), 1],
              [tile("histogram", { channel: "math.long_g", condition: "long_g < -0.2 g" }), 1],
            ),
            1,
          ],
        ),
      },
      {
        id: "engine",
        name: names.engine,
        layout: split(
          "row",
          [
            traces(
              pane("rpm", 1.5),
              pane("gear", 0.5),
              pane("throttle", 0.9, { fill: true }),
              pane("water_temp", 0.7),
              pane("oil_temp", 0.7),
              pane("oil_pressure", 0.7),
              pane("battery", 0.7),
            ),
            1.8,
          ],
          [
            split(
              "column",
              [tile("histogram", { channel: "rpm" }), 1],
              [tile("scatter", { x: "speed", y: "rpm" }), 1],
            ),
            1,
          ],
        ),
      },
      {
        id: "chassis",
        name: names.chassis,
        layout: split(
          "row",
          [
            split(
              "column",
              [tile("histogram", { channel: "fork_travel" }), 1.1],
              [
                tile("report", {
                  rows: [
                    { channel: "speed", show: "max" },
                    { channel: "speed", show: "min" },
                    { channel: "lean", show: "max" },
                    { channel: "lean", show: "min" },
                    { channel: "math.long_g", show: "max" },
                    { channel: "math.long_g", show: "min" },
                    { channel: "brake", show: "max" },
                    { channel: "fork_travel", show: "max" },
                    { channel: "rpm", show: "max" },
                    { channel: "water_temp", show: "max" },
                  ],
                }),
                1,
              ],
            ),
            1.1,
          ],
          [tile("scatter", { x: "math.lat_g", y: "math.long_g", circle: true }), 1],
        ),
      },
    ],
  };
}
