/** Studio without the app: the service runs in this page. */

import type { Host } from "../src/service/client.ts";
import type { Event } from "../src/service/types.ts";

export type ToWorker =
  | { do: "begin"; program: string }
  | { do: "call"; id: number; request: string }
  /** What people chose, by the paths that the next request has. */
  | { do: "give"; files: [path: string, file: File][] }
  /** The page shows something, so there is time for the rest. */
  | { do: "catch-up" };

export type FromWorker =
  | { is: "reply"; id: number; kind: number; bytes: Uint8Array<ArrayBuffer> }
  | { is: "event"; text: string }
  | { is: "file"; name: string; bytes: Uint8Array<ArrayBuffer> }
  /** Another page has the data open. This one waits for it. */
  | { is: "taken" }
  /** This browser keeps nothing. */
  | { is: "forgets" }
  /** The program did not load, or cannot run here. */
  | { is: "fails" };

/** Lets people save a file where they want, or puts it with their downloads. */
function download(name: string, bytes: Uint8Array<ArrayBuffer>) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([bytes]));
  link.download = name;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

function choose(folder: boolean): Promise<File[]> {
  const input = document.createElement("input");
  input.type = "file";
  input.multiple = true;
  // No endings: phones then hide the files whose kind they do not know.
  input.webkitdirectory = folder;
  return new Promise((done) => {
    input.onchange = () => done([...(input.files ?? [])]);
    input.oncancel = () => done([]);
    input.click();
  });
}

/** All files in what was dropped, with their paths. */
async function unfold(entry: FileSystemEntry): Promise<[string, File][]> {
  if (entry.isFile) {
    const file = await new Promise<File>((done, fail) =>
      (entry as FileSystemFileEntry).file(done, fail),
    );
    return [[entry.fullPath.slice(1), file]];
  }
  const reader = (entry as FileSystemDirectoryEntry).createReader();
  const found: [string, File][] = [];
  for (;;) {
    // It gives a part of them each time.
    const some = await new Promise<FileSystemEntry[]>((done, fail) =>
      reader.readEntries(done, fail),
    );
    if (some.length === 0) return found;
    for (const it of some) found.push(...(await unfold(it)));
  }
}

interface Waiting {
  done(value: unknown): void;
  fail(reason: unknown): void;
}

export function page(program: string, tell: (what: "taken" | "forgets" | "fails") => void): Host {
  const worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
  const send = (message: ToWorker) => worker.postMessage(message);
  const waiting = new Map<number, Waiting>();
  let heard: (event: Event) => void = () => {};
  let calls = 0;
  worker.onmessage = ({ data }: MessageEvent<FromWorker>) => {
    switch (data.is) {
      case "reply": {
        const { done, fail } = waiting.get(data.id) ?? {};
        waiting.delete(data.id);
        if (data.kind === 1) done?.(data.bytes.buffer);
        else (data.kind === 0 ? done : fail)?.(JSON.parse(new TextDecoder().decode(data.bytes)));
        // The first one is what the page begins with.
        if (data.id === 1) window.setTimeout(() => send({ do: "catch-up" }), 1000);
        break;
      }
      case "event":
        heard(JSON.parse(data.text));
        break;
      case "file":
        download(data.name, data.bytes);
        break;
      default:
        tell(data.is);
    }
  };
  worker.onerror = () => tell("fails");
  send({ do: "begin", program });

  /** Gives the paths by which the service can import them. */
  const give = (files: [string, File][]): string[] => {
    if (files.length === 0) return [];
    send({ do: "give", files });
    // Or the browser may delete all of it once it runs out of space.
    void navigator.storage?.persist?.();
    return [...new Set(files.map(([path]) => `/in/${path.split("/")[0]}`))];
  };

  return {
    call: (request) =>
      new Promise((done, fail) => {
        calls += 1;
        waiting.set(calls, { done, fail });
        send({ do: "call", id: calls, request });
      }),
    listen(handler) {
      heard = handler;
    },
    async pick({ folder = false }) {
      const files = await choose(folder);
      return give(files.map((it) => [it.webkitRelativePath || it.name, it]));
    },
    saveAs: async (name) => `/out/${name}`,
    browse: async (url) => window.open(url, "_blank", "noreferrer"),
    onDrop(handler) {
      const stop = new AbortController();
      const on = <Kind extends "dragover" | "dragleave" | "drop">(
        kind: Kind,
        work: (event: DragEvent) => void,
      ) => {
        const listener = (event: DragEvent) => {
          if (!event.dataTransfer?.types.includes("Files")) return;
          event.preventDefault();
          work(event);
        };
        window.addEventListener(kind, listener, { signal: stop.signal });
      };
      on("dragover", () => handler({ over: true }));
      on("dragleave", (event) => {
        if (!event.relatedTarget) handler({ over: false });
      });
      on("drop", (event) => {
        const entries = [...(event.dataTransfer?.items ?? [])].flatMap(
          (it) => it.webkitGetAsEntry() ?? [],
        );
        void Promise.all(entries.map(unfold)).then(
          (files) => handler({ over: false, paths: give(files.flat()) }),
          () => handler({ over: false }),
        );
      });
      return () => stop.abort();
    },
  };
}
