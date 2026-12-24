import { expect, test } from "vitest";
import type { DeviceInfo } from "../src/service/types.ts";
import { withTyped } from "../src/state/studio.ts";

const device = (name: string, address: string, known = false): DeviceInfo => ({
  name,
  address,
  protocol: "test",
  known,
  near: true,
});

test("a typed address stays until its device is there", () => {
  const typed = device("10.0.0.2:1", "10.0.0.2:1");
  const other = device("Other", "10.0.0.3:1");
  expect(withTyped([other], [typed])).toEqual([other, typed]);

  const paired = device("Logger", "10.0.0.2:1", true);
  expect(withTyped([other, paired], [other, typed])).toEqual([other, paired]);
  expect(withTyped([other], [other, paired])).toEqual([other]);
});
