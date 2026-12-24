import { expect, test } from "vitest";
import {
  configure,
  insert,
  isSplit,
  move,
  remove,
  resize,
  split,
  swap,
  type Tile,
  tiles,
} from "../src/layout/tree.ts";

const tile = (id: string): Tile => ({ id, type: id, settings: {} });
const names = (node: Parameters<typeof tiles>[0]) => tiles(node).map((it) => it.id);

/** a | (b over c) */
const sheet = () =>
  split("row", [tile("a"), 2], [split("column", [tile("b"), 1], [tile("c"), 1]), 1]);

test("removing leaves no split around a single tile", () => {
  const left = remove(sheet(), "b");
  expect(names(left)).toEqual(["a", "c"]);
  expect(left && isSplit(left) && left.parts.every((it) => !isSplit(it))).toBe(true);
  expect(remove(tile("a"), "a")).toBeNull();
});

test("a row put into a row joins it and keeps the sizes", () => {
  const wider = insert(sheet(), "a", "left", tile("d"));
  expect(names(wider)).toEqual(["d", "a", "b", "c"]);
  expect(isSplit(wider) && wider.sizes).toEqual([1, 1, 1]);
  const higher = insert(sheet(), "a", "bottom", tile("d"));
  expect(isSplit(higher) && higher.parts.length).toBe(2);
});

test("tiles move and change places", () => {
  expect(names(move(sheet(), "a", "c", "bottom"))).toEqual(["b", "c", "a"]);
  expect(names(swap(sheet(), "a", "c"))).toEqual(["c", "b", "a"]);
  const same = sheet();
  expect(move(same, "a", "a", "left")).toBe(same);
});

test("changes make a new tree and leave the old one", () => {
  const old = sheet();
  const changed = configure(old, "b", { channel: "speed" });
  expect(tiles(changed).find((it) => it.id === "b")?.settings).toEqual({ channel: "speed" });
  expect(tiles(old).find((it) => it.id === "b")?.settings).toEqual({});
  const sized = resize(old, old.id, [1, 3]);
  expect(isSplit(sized) && sized.sizes).toEqual([1, 3]);
});
