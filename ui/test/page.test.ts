import { existsSync, readFileSync } from "node:fs";
import { expect, test } from "vitest";
import type { Request, Start } from "../src/service/types.ts";
import { Disk, type Drawer, File, Folder, Held } from "../web/files.ts";
import { System } from "../web/system.ts";

/** A file of the browser, without one. */
class Memory implements Drawer {
  held = new Held();
  /** Fails once there is more than this. */
  room = Number.POSITIVE_INFINITY;
  read = (into: Uint8Array, { at }: { at: number }) => this.held.read(at, into);
  write = (from: Uint8Array, { at }: { at: number }) => {
    if (at + from.length > this.room) throw new DOMException("full", "QuotaExceededError");
    this.held.write(at, from);
    return from.length;
  };
  truncate = (size: number) => {
    if (size < this.held.size) this.held = new Held(this.held.bytes.slice(0, size));
  };
  getSize = () => this.held.size;
  flush = () => {};
}

const drawers = () => [new Memory(), new Memory(), new Memory()] as const;
const open = ([bytes, ...lists]: readonly Memory[]) => new Disk(bytes, lists);
const file = (text: string) => new File(new Held(new TextEncoder().encode(text)));
const textOf = (folder: Folder, name: string) => {
  const found = folder.inside.get(name);
  if (!(found instanceof File)) return undefined;
  const bytes = new Uint8Array(found.content.size);
  found.content.read(0, bytes);
  return new TextDecoder().decode(bytes);
};

test("files are still there next time", () => {
  const all = drawers();
  const disk = open(all);
  disk.root.folder("a").inside.set("one", file("first"));
  disk.root.folder("a").folder("empty");
  disk.keep();
  disk.root.inside.set("two", file("second"));
  const again = open(all);
  expect(textOf(again.root.folder("a"), "one")).toBe("first");
  expect(again.root.folder("a").inside.get("empty")).toBeInstanceOf(Folder);
  // Nobody kept it.
  expect(again.root.inside.has("two")).toBe(false);
});

test("a list that was cut off does not count", () => {
  const all = drawers();
  const disk = open(all);
  for (const text of ["old", "new"]) {
    disk.root.inside.set("it", file(text));
    disk.keep();
  }
  expect(textOf(open(all).root, "it")).toBe("new");
  // The two lists take turns.
  all[1].truncate(all[1].getSize() - 5);
  expect(textOf(open(all).root, "it")).toBe("old");
});

test("nothing stays of what does not fit", () => {
  const all = drawers();
  const disk = open(all);
  disk.root.inside.set("small", file("fits"));
  disk.keep();
  all[0].room = 100;
  disk.root.inside.set("large", file("x".repeat(1000)));
  expect(() => disk.keep()).toThrow("full");
  disk.restore();
  expect([...disk.root.inside.keys()]).toEqual(["small"]);
  expect(textOf(disk.root, "small")).toBe("fits");
});

test("the space of files that are gone is used again", () => {
  const all = drawers();
  const disk = open(all);
  for (let round = 0; round < 20; round++) {
    disk.root.inside.set("it", file(String(round).repeat(1000)));
    disk.root.inside.set("other", file("x"));
    disk.keep();
  }
  expect(all[0].getSize()).toBeLessThan(5000);
  expect(textOf(open(all).root, "it")).toBe("19".repeat(1000));
});

const PROGRAM = new URL("../../target/wasm32-wasip1/release/studio_web.wasm", import.meta.url);

/** The service with a disk, as the worker has it. */
async function service(disk: Disk) {
  let reply = new Uint8Array();
  const events: string[] = [];
  const files = new Map<string, Uint8Array>();
  const system = new System(disk, (path, bytes) => {
    if (path === "page/reply") reply = bytes;
    else if (path === "page/event") events.push(JSON.parse(new TextDecoder().decode(bytes)).is);
    else files.set(path, bytes);
  });
  const { call } = await system.start(new WebAssembly.Module(readFileSync(PROGRAM)));
  const ask = (request: Request) => {
    system.request = new TextEncoder().encode(JSON.stringify(request));
    const kind = (call as () => number)();
    return { kind, bytes: reply, json: () => JSON.parse(new TextDecoder().decode(reply)) };
  };
  return { ask, events, files, system };
}

// `just page` makes it.
test.skipIf(!process.env.CI && !existsSync(PROGRAM))("the service runs in a page", async () => {
  const all = drawers();
  const disk = open(all);
  const { ask, events, files, system } = await service(disk);
  const id: string = ask({ do: "add_example" }).json();
  expect(events).toEqual(["tracks", "sessions"]);
  const detail = ask({ do: "open", id }).json();
  expect(detail.laps).toHaveLength(8);
  const part = { lap: detail.laps[0].number, axis: "distance", range: null } as const;
  const series = ask({ do: "series", id, part, channels: ["speed", "nothing"] });
  const view = new DataView(series.bytes.buffer);
  const points = view.getUint32(8, true);
  expect([series.kind, points > 1000, view.getUint32(12, true)]).toEqual([1, true, 2]);
  expect(series.bytes).toHaveLength(16 + 2 * 4 + points * 4);
  expect(ask({ do: "open", id: "nobody" })).toMatchObject({ kind: 2 });
  disk.keep();

  // Out of the page and back into another one.
  ask({ do: "export_sessions", ids: [id], path: "/out/it.zip" });
  const archive = files.get("out/it.zip") as Uint8Array<ArrayBuffer>;
  const other = await service(new Disk());
  other.system.folder("in").inside.set("it.zip", new File(new Held(archive)));
  expect(other.ask({ do: "import", paths: ["/in/it.zip"] }).json().added).toEqual([id]);

  // Images come from the internet, which the page asks.
  const [lat, lon] = [46.86, 3.16];
  expect(ask({ do: "find_imagery", lat, lon }).json()).toMatchObject({ kind: "device" });
  const [address = ""] = system.wanted;
  expect(address).toMatch(/^https:\/\/.+16/);
  system.web.set(address, new Uint8Array(5000));
  expect(ask({ do: "find_imagery", lat, lon }).json()).toHaveProperty("credit");

  const again = await service(open(all));
  const start: Start = again.ask({ do: "start" }).json();
  expect(start.sessions.map((it) => it.id)).toEqual([id]);
  expect([start.folder, start.receiver, start.catalog.devices]).toEqual([null, null, []]);
});
