/**
 * The files that the service sees in a browser. Those in the data folder are
 * kept in one large file of the browser, next to a list of where each of them
 * is. The list is written last, so that everything of a call is kept, or
 * nothing of it.
 */

/** Bytes that the service wrote and that are only in memory. */
export class Held {
  constructor(
    public bytes = new Uint8Array(),
    public size = bytes.length,
  ) {}

  read(at: number, into: Uint8Array): number {
    const part = this.bytes.subarray(at, Math.min(this.size, at + into.length));
    into.set(part);
    return part.length;
  }

  write(at: number, from: Uint8Array) {
    const end = at + from.length;
    if (end > this.bytes.length) {
      const more = new Uint8Array(Math.max(end, this.bytes.length * 2));
      more.set(this.bytes.subarray(0, this.size));
      this.bytes = more;
    }
    this.bytes.set(from, at);
    this.size = Math.max(this.size, end);
  }

  all(): Uint8Array<ArrayBuffer> {
    return this.bytes.slice(0, this.size);
  }
}

/** Where the bytes of a file are in the large one. */
class Kept {
  constructor(
    readonly drawer: Drawer,
    readonly at: number,
    readonly size: number,
  ) {}

  read(at: number, into: Uint8Array): number {
    const length = Math.max(0, Math.min(into.length, this.size - at));
    return length && this.drawer.read(into.subarray(0, length), { at: this.at + at });
  }
}

/** So much of a file is read at once, as each time takes a while. */
const WINDOW = 4 << 20;

declare const FileReaderSync: new () => { readAsArrayBuffer(from: Blob): ArrayBuffer };

/** A file that somebody chose. The browser reads it when it is needed. */
class Given {
  readonly size: number;
  private from = 0;
  private window = new Uint8Array();

  constructor(private readonly blob: Blob) {
    this.size = blob.size;
  }

  read(at: number, into: Uint8Array): number {
    if (at >= this.size) return 0;
    if (at < this.from || at >= this.from + this.window.length) {
      const part = this.blob.slice(at, at + Math.max(WINDOW, into.length));
      this.window = new Uint8Array(new FileReaderSync().readAsArrayBuffer(part));
      this.from = at;
    }
    const part = this.window.subarray(at - this.from, at - this.from + into.length);
    into.set(part);
    return part.length;
  }
}

export class File {
  /** Unix time in milliseconds. */
  time = Date.now();
  constructor(public content: Held | Kept | Given = new Held()) {}
}

export class Folder {
  readonly inside = new Map<string, File | Folder>();

  folder(name: string): Folder {
    let found = this.inside.get(name);
    if (!(found instanceof Folder)) {
      found = new Folder();
      this.inside.set(name, found);
    }
    return found;
  }

  /** Puts a chosen file at its place, with the folders above it. */
  give(path: string[], file: globalThis.File) {
    const [name = "", ...rest] = path;
    if (rest.length > 0) {
      this.folder(name).give(rest, file);
      return;
    }
    const given = new File(new Given(file));
    given.time = file.lastModified;
    this.inside.set(name, given);
  }
}

/** One file of the browser that only this page has open. */
export interface Drawer {
  read(into: Uint8Array, options: { at: number }): number;
  write(from: Uint8Array, options: { at: number }): number;
  truncate(size: number): void;
  getSize(): number;
  flush(): void;
}

type Listed = [at: number, size: number, time: number] | { [name: string]: Listed };

interface List {
  /** The higher one counts, if both can be read. */
  turn: number;
  files: { [name: string]: Listed };
}

function readList(drawer: Drawer): List | null {
  const bytes = new Uint8Array(drawer.getSize());
  drawer.read(bytes, { at: 0 });
  try {
    return JSON.parse(new TextDecoder().decode(bytes));
  } catch {
    // Nothing yet, or it ended in the middle of writing it.
    return null;
  }
}

export class Disk {
  root = new Folder();
  private turn = 0;
  /** Parts of the large file that no list needs, the first one first. */
  private free: { at: number; size: number }[] = [];

  /** Without a place to keep anything, all of it is in memory. */
  constructor(
    private readonly bytes?: Drawer,
    private readonly lists: Drawer[] = [],
  ) {
    this.restore();
  }

  /** Back to how it was after the last `keep`. */
  restore() {
    const { bytes, lists } = this;
    if (!bytes) return;
    const found = lists.map(readList).filter((it) => it !== null);
    const last = found.sort((a, b) => b.turn - a.turn)[0];
    this.turn = last?.turn ?? 0;
    this.root = new Folder();
    const add = (to: Folder, files: List["files"]) => {
      for (const [name, it] of Object.entries(files)) {
        if (Array.isArray(it)) {
          const file = new File(new Kept(bytes, it[0], it[1]));
          file.time = it[2];
          to.inside.set(name, file);
        } else {
          add(to.folder(name), it);
        }
      }
    };
    add(this.root, last?.files ?? {});
    this.findFree();
  }

  /** Moves a file that is complete out of the memory. */
  store(file: File) {
    const { bytes } = this;
    if (!bytes || !(file.content instanceof Held)) return;
    const { size } = file.content;
    const place = this.free.find((it) => it.size >= size);
    if (!place) return;
    const written = bytes.write(file.content.bytes.subarray(0, size), { at: place.at });
    if (written < size) throw new Error("no space left");
    file.content = new Kept(bytes, place.at, size);
    place.at += size;
    place.size -= size;
  }

  /** Makes sure that all changes are still there next time. */
  keep() {
    const next = this.lists[(this.turn + 1) % 2];
    if (!this.bytes || !next) return;
    const list = (folder: Folder) => {
      const files: List["files"] = {};
      for (const [name, it] of folder.inside) {
        if (it instanceof Folder) {
          files[name] = list(it);
        } else {
          this.store(it);
          if (it.content instanceof Kept) files[name] = [it.content.at, it.content.size, it.time];
        }
      }
      return files;
    };
    const files = list(this.root);
    this.bytes.flush();
    this.turn += 1;
    const text = new TextEncoder().encode(JSON.stringify({ turn: this.turn, files }));
    if (next.write(text, { at: 0 }) < text.length) throw new Error("no space left");
    next.truncate(text.length);
    next.flush();
    // Only now does nothing need the bytes of files that are gone.
    this.bytes.truncate(this.findFree());
  }

  /** Gives the end of the last file. */
  private findFree(): number {
    const used: Kept[] = [];
    const look = (folder: Folder) => {
      for (const it of folder.inside.values()) {
        if (it instanceof Folder) look(it);
        else if (it.content instanceof Kept) used.push(it.content);
      }
    };
    look(this.root);
    used.sort((a, b) => a.at - b.at);
    let end = 0;
    this.free = [];
    for (const { at, size } of used) {
      if (at > end) this.free.push({ at: end, size: at - end });
      end = Math.max(end, at + size);
    }
    this.free.push({ at: end, size: Number.POSITIVE_INFINITY });
    return end;
  }
}
