/**
 * The part of a system that the service needs, for a program made for WASI
 * (`wasi_snapshot_preview1`): files, a clock and random numbers.
 */

import { type Disk, File, Folder, Held } from "./files.ts";

/** What went wrong, as the program knows it. */
const PROBLEM = {
  access: 2,
  handle: 8,
  exists: 20,
  invalid: 28,
  io: 29,
  isFolder: 31,
  notThere: 44,
  space: 51,
  unknown: 52,
  noFolder: 54,
  notEmpty: 55,
} as const;

export class Problem extends Error {
  constructor(readonly kind: keyof typeof PROBLEM) {
    super(kind);
  }
}

/** Whether the browser has no room left for this page. */
export function isFull({ name, message }: Error): boolean {
  return /quota|space/i.test(name + message);
}

interface Open {
  node: File | Folder;
  at: number;
  append: boolean;
  /** Written since it was opened. */
  changed: boolean;
  /** Takes what was written, if it is not a file that stays. */
  tell?: (bytes: Uint8Array<ArrayBuffer>) => void;
}

/** The first file that the program opens is the fourth one. */
const ROOT = 3;

export class System {
  /** The data folder, and one with what people chose. */
  private readonly root = new Folder();
  private readonly open = new Map<number, Open>();
  private memory = new WebAssembly.Memory({ initial: 0 });
  /** Something is not kept yet. */
  changed = false;
  /** What the program is asked for. */
  request: Uint8Array<ArrayBuffer> = new Uint8Array();
  /** Of the internet: what was there, or why nothing was. */
  web = new Map<string, Uint8Array<ArrayBuffer> | keyof typeof PROBLEM>();
  /** Addresses that the program asked for and that are not in `web`. */
  readonly wanted = new Set<string>();

  /** Files outside of the two folders are for the page, once they are closed. */
  constructor(
    private readonly disk: Disk,
    private readonly tell: (path: string, bytes: Uint8Array<ArrayBuffer>) => void,
  ) {}

  folder(name: string): Folder {
    return this.root.folder(name);
  }

  /** Runs the program from its beginning. */
  async start(program: WebAssembly.Module): Promise<WebAssembly.Exports> {
    this.open.clear();
    this.root.inside.set("data", this.disk.root);
    this.open.set(ROOT, { node: this.root, at: 0, append: false, changed: false });
    const functions = Object.entries(this.functions()).map(([name, it]) => [name, this.safe(it)]);
    const { exports } = await WebAssembly.instantiate(program, {
      wasi_snapshot_preview1: Object.fromEntries(functions),
    });
    this.memory = exports.memory as WebAssembly.Memory;
    (exports.__wasm_call_ctors as () => void)();
    return exports;
  }

  /** The program gets a number for what goes wrong. */
  private safe(work: (...values: never[]) => void) {
    return (...values: never[]) => {
      try {
        work(...values);
        return 0;
      } catch (error) {
        if (error instanceof Problem) return PROBLEM[error.kind];
        return PROBLEM[error instanceof Error && isFull(error) ? "space" : "io"];
      }
    };
  }

  private get view() {
    return new DataView(this.memory.buffer);
  }

  private bytes(at: number, length: number) {
    return new Uint8Array(this.memory.buffer, at, length);
  }

  private text(at: number, length: number) {
    return new TextDecoder().decode(this.bytes(at, length));
  }

  private handle(number: number): Open {
    const open = this.open.get(number);
    if (!open) throw new Problem("handle");
    return open;
  }

  private file(number: number): Open & { node: File } {
    const open = this.handle(number);
    if (open.node instanceof Folder) throw new Problem("isFolder");
    return open as Open & { node: File };
  }

  /** The folder that something is in, and its name there. */
  private place(number: number, at: number, length: number) {
    let folder = this.handle(number).node;
    const parts = this.text(at, length)
      .split("/")
      .filter((it) => it && it !== ".");
    const name = parts.pop() ?? "";
    for (const part of parts) {
      const next = folder instanceof Folder ? folder.inside.get(part) : undefined;
      if (!next) throw new Problem("notThere");
      folder = next;
    }
    if (!(folder instanceof Folder)) throw new Problem("noFolder");
    return { folder, name, node: name ? folder.inside.get(name) : folder };
  }

  private there(number: number, at: number, length: number) {
    const { folder, name, node } = this.place(number, at, length);
    if (!node) throw new Problem("notThere");
    return { folder, name, node };
  }

  /** Finds a file or a folder to open, or makes the file. */
  private find(number: number, at: number, length: number, how: number): File | Folder {
    const [create, folderOnly, isNew, empty] = [1, 2, 4, 8].map((it) => (how & it) !== 0);
    const { folder, name, node } = this.place(number, at, length);
    if (node && create && isNew) throw new Problem("exists");
    if (node instanceof File && folderOnly) throw new Problem("noFolder");
    if (node && !(empty && node instanceof File)) return node;
    if (!node && !create) throw new Problem("notThere");
    const file = node ?? new File();
    if (node) node.content = new Held();
    else folder.inside.set(name, file);
    this.changed = true;
    return file;
  }

  private writeStat(to: number, node: File | Folder) {
    const { view } = this;
    const isFile = node instanceof File;
    const time = isFile ? BigInt(Math.round(node.time)) * 1_000_000n : 0n;
    this.bytes(to, 64).fill(0);
    view.setBigUint64(to + 8, 1n, true);
    view.setUint8(to + 16, isFile ? 4 : 3);
    view.setBigUint64(to + 24, 1n, true);
    view.setBigUint64(to + 32, BigInt(isFile ? node.content.size : 0), true);
    for (const at of [40, 48, 56]) view.setBigUint64(to + at, time, true);
  }

  /** Goes through the parts of the memory that a read or a write is about. */
  private *parts(at: number, count: number) {
    for (let index = 0; index < count; index++) {
      const { view } = this;
      const part = at + 8 * index;
      yield this.bytes(view.getUint32(part, true), view.getUint32(part + 4, true));
    }
  }

  /** What is neither in the data folder nor chosen by people. */
  private special(path: string): Omit<Open, "at" | "append" | "changed"> {
    if (path === "page/request") return { node: new File(new Held(this.request)) };
    const address = /^web\/(.+)/.exec(path)?.[1];
    if (!address) return { node: new File(), tell: (bytes) => this.tell(path, bytes) };
    // What was asked for before is there. The others come later.
    const found = this.web.get(address);
    if (!found) {
      this.wanted.add(address);
      throw new Problem("io");
    }
    if (typeof found === "string") throw new Problem(found);
    return { node: new File(new Held(found)) };
  }

  private functions() {
    return {
      environ_sizes_get: (count: number, size: number) => {
        this.view.setUint32(count, 0, true);
        this.view.setUint32(size, 0, true);
      },
      environ_get: () => {},
      clock_time_get: (_clock: number, _precision: bigint, to: number) => {
        const now = performance.timeOrigin + performance.now();
        this.view.setBigUint64(to, BigInt(Math.round(now * 1000)) * 1000n, true);
      },
      random_get: (to: number, length: number) => {
        // It gives no more than this at once.
        for (let at = 0; at < length; at += 65536) {
          crypto.getRandomValues(this.bytes(to + at, Math.min(65536, length - at)));
        }
      },
      proc_exit: (code: number) => {
        throw new Error(`the program ended with ${code}`);
      },

      // The program finds out where it may open files.
      fd_prestat_get: (number: number, to: number) => {
        if (number !== ROOT) throw new Problem("handle");
        this.view.setUint32(to, 0, true);
        this.view.setUint32(to + 4, 1, true);
      },
      fd_prestat_dir_name: (_number: number, to: number) => {
        this.view.setUint8(to, "/".charCodeAt(0));
      },

      path_open: (
        number: number,
        _links: number,
        at: number,
        length: number,
        how: number,
        _rights: bigint,
        _inherited: bigint,
        flags: number,
        to: number,
      ) => {
        const path = this.text(at, length);
        const stays = number !== ROOT || this.root.inside.has(path.split("/")[0] ?? "");
        const found = stays ? { node: this.find(number, at, length, how) } : this.special(path);
        let free = ROOT + 1;
        while (this.open.has(free)) free += 1;
        this.open.set(free, { ...found, at: 0, append: (flags & 1) !== 0, changed: false });
        this.view.setUint32(to, free, true);
      },
      fd_close: (number: number) => {
        const { node, changed, tell } = this.handle(number);
        this.open.delete(number);
        if (!(node instanceof File)) return;
        if (tell) tell((node.content as Held).all());
        else if (changed) this.disk.store(node);
      },
      fd_read: (number: number, parts: number, count: number, done: number) => {
        const open = this.file(number);
        let total = 0;
        for (const part of this.parts(parts, count)) {
          const length = open.node.content.read(open.at, part);
          open.at += length;
          total += length;
          if (length < part.length) break;
        }
        this.view.setUint32(done, total, true);
      },
      fd_write: (number: number, parts: number, count: number, done: number) => {
        let total = 0;
        for (const part of this.parts(parts, count)) {
          total += part.length;
          if (number < ROOT) {
            console.error(new TextDecoder().decode(part));
            continue;
          }
          const open = this.file(number);
          const held = this.held(open);
          if (open.append) open.at = held.size;
          held.write(open.at, part);
          open.at += part.length;
        }
        this.view.setUint32(done, total, true);
      },
      fd_seek: (number: number, by: bigint, from: number, to: number) => {
        const open = this.file(number);
        const at = Number(by) + ([0, open.at, open.node.content.size][from] ?? 0);
        if (at < 0) throw new Problem("invalid");
        open.at = at;
        this.view.setBigUint64(to, BigInt(at), true);
      },
      // Everything is kept at the end of a call.
      fd_sync: () => {},
      fd_filestat_set_size: (number: number, size: bigint) => {
        const held = this.held(this.file(number));
        const [length, before] = [Number(size), held.size];
        if (length > before) held.write(before, new Uint8Array(length - before));
        held.size = length;
      },
      fd_filestat_set_times: (number: number, _read: bigint, written: bigint, which: number) => {
        const { node } = this.file(number);
        if (which & 4) node.time = Number(written / 1_000_000n);
        if (which & 8) node.time = Date.now();
        this.changed = true;
      },
      fd_fdstat_get: (number: number, to: number) => {
        const isFolder = number >= ROOT && this.handle(number).node instanceof Folder;
        this.bytes(to, 24).fill(0);
        this.view.setUint8(to, number < ROOT ? 2 : isFolder ? 3 : 4);
        // It may do everything.
        this.bytes(to + 8, 16).fill(0xff);
      },
      fd_filestat_get: (number: number, to: number) => {
        this.writeStat(to, this.handle(number).node);
      },
      fd_readdir: (number: number, to: number, room: number, from: bigint, done: number) => {
        const { node } = this.handle(number);
        if (!(node instanceof Folder)) throw new Problem("noFolder");
        let used = 0;
        const entries = [...node.inside].slice(Number(from));
        for (const [index, [name, it]] of entries.entries()) {
          const text = new TextEncoder().encode(name);
          const entry = new Uint8Array(24 + text.length);
          const view = new DataView(entry.buffer);
          view.setBigUint64(0, from + BigInt(index + 1), true);
          view.setBigUint64(8, 1n, true);
          view.setUint32(16, text.length, true);
          view.setUint8(20, it instanceof Folder ? 3 : 4);
          entry.set(text, 24);
          // One that is cut off tells that there is more.
          const part = entry.subarray(0, room - used);
          this.bytes(to + used, part.length).set(part);
          used += part.length;
          if (used === room) break;
        }
        this.view.setUint32(done, used, true);
      },

      path_filestat_get: (
        number: number,
        _links: number,
        at: number,
        length: number,
        to: number,
      ) => {
        this.writeStat(to, this.there(number, at, length).node);
      },
      path_create_directory: (number: number, at: number, length: number) => {
        const { folder, name, node } = this.place(number, at, length);
        if (node) throw new Problem("exists");
        folder.folder(name);
        this.changed = true;
      },
      path_remove_directory: (number: number, at: number, length: number) => {
        const { folder, name, node } = this.there(number, at, length);
        if (!(node instanceof Folder)) throw new Problem("noFolder");
        if (node.inside.size > 0) throw new Problem("notEmpty");
        folder.inside.delete(name);
        this.changed = true;
      },
      path_unlink_file: (number: number, at: number, length: number) => {
        const { folder, name, node } = this.there(number, at, length);
        if (node instanceof Folder) throw new Problem("isFolder");
        folder.inside.delete(name);
        this.changed = true;
      },
      path_rename: (
        number: number,
        at: number,
        length: number,
        newNumber: number,
        newAt: number,
        newLength: number,
      ) => {
        const from = this.there(number, at, length);
        const to = this.place(newNumber, newAt, newLength);
        if (to.node instanceof Folder && to.node.inside.size > 0) throw new Problem("notEmpty");
        from.folder.inside.delete(from.name);
        to.folder.inside.set(to.name, from.node);
        this.changed = true;
      },
      // There are no links.
      path_link: () => {
        throw new Problem("unknown");
      },
      path_readlink: () => {
        throw new Problem("invalid");
      },
    };
  }

  /** The bytes of a file, in memory to change them. */
  private held(open: Open & { node: File }): Held {
    open.changed = true;
    if (!open.tell) this.changed = true;
    const { content } = open.node;
    if (content instanceof Held) return content;
    const held = new Held(new Uint8Array(content.size));
    content.read(0, held.bytes);
    open.node.content = held;
    return held;
  }
}
