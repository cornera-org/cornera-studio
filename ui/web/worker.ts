/** Runs the service, so that the page never waits for it. */

import { Disk, type Drawer } from "./files.ts";
import type { FromWorker, ToWorker } from "./host.ts";
import { isFull, System } from "./system.ts";

/** Where the browser keeps the data. */
const PLACE = "cornera-studio";
/** For how long another page may take to let go of it, in milliseconds. */
const PATIENCE = 2000;
/** What came from the internet may be written later, in milliseconds. */
const LATER = 1000;

function post(message: FromWorker, move: Transferable[] = []) {
  self.postMessage(message, { transfer: move });
}

const sleep = (time: number) => new Promise((done) => setTimeout(done, time));

/** Only one page can have the files open. This waits until it is this one. */
async function openDisk(): Promise<Disk> {
  let folder: FileSystemDirectoryHandle;
  try {
    const root = await navigator.storage.getDirectory();
    folder = await root.getDirectoryHandle(PLACE, { create: true });
  } catch {
    // Private windows of some browsers keep nothing.
    post({ is: "forgets" });
    return new Disk();
  }
  type Opens = { createSyncAccessHandle(): Promise<Drawer & { close(): void }> };
  const names = ["data", "list-0", "list-1"];
  const begun = Date.now();
  for (;;) {
    const open: (Drawer & { close(): void })[] = [];
    try {
      for (const name of names) {
        const file = await folder.getFileHandle(name, { create: true });
        open.push(await (file as unknown as Opens).createSyncAccessHandle());
      }
      return new Disk(open[0], open.slice(1));
    } catch {
      for (const it of open) it.close();
      if (Date.now() - begun > PATIENCE) post({ is: "taken" });
      await sleep(300);
    }
  }
}

interface Reply {
  kind: number;
  bytes: Uint8Array<ArrayBuffer>;
}

let reply: Uint8Array<ArrayBuffer> = new Uint8Array();
/** What happened in a call. Pages hear of it once it is kept. */
let events: string[] = [];

function written(path: string, bytes: Uint8Array<ArrayBuffer>) {
  if (path === "page/reply") reply = bytes;
  else if (path === "page/event") events.push(new TextDecoder().decode(bytes));
  else post({ is: "file", name: path.replace(/^.*\//, ""), bytes }, [bytes.buffer]);
}

async function begin(address: string) {
  const program = fetch(address).then(async (it) => WebAssembly.compile(await it.arrayBuffer()));
  const disk = await openDisk();
  const system = new System(disk, written);
  let service = await system.start(await program);
  let timer = 0;

  const keep = () => {
    if (!system.changed) return;
    disk.keep();
    system.changed = false;
  };
  const announce = () => {
    for (const text of events) post({ is: "event", text });
    events = [];
  };

  /** After something went wrong, it goes on with what was kept. */
  const again = async (error: unknown): Promise<Reply> => {
    console.error(error);
    disk.restore();
    system.changed = false;
    events = [];
    service = await system.start(await program);
    const full = error instanceof Error && isFull(error);
    const reason = { kind: full ? "file" : "request", detail: full ? "no space left" : `${error}` };
    return { kind: 2, bytes: new TextEncoder().encode(JSON.stringify(reason)) };
  };

  return {
    system,
    async call(request: string, web: System["web"]): Promise<Reply> {
      system.request = new TextEncoder().encode(request);
      system.web = web;
      system.wanted.clear();
      try {
        const kind = (service.call as () => number)();
        if (web.size === 0) keep();
        else if (timer === 0) {
          timer = self.setTimeout(() => {
            timer = 0;
            last = last.then(async () => {
              try {
                keep();
              } catch (error) {
                await again(error);
              }
            });
          }, LATER);
        }
        announce();
        return { kind, bytes: reply };
      } catch (error) {
        return again(error);
      }
    },
    async catchUp() {
      try {
        (service.catch_up as () => void)();
        keep();
        announce();
      } catch (error) {
        await again(error);
      }
    },
  };
}

/** What a server answers, or why there is nothing. */
async function get(
  address: string,
): Promise<Uint8Array<ArrayBuffer> | "notThere" | "access" | "io"> {
  try {
    const answer = await fetch(address, { credentials: "omit", referrerPolicy: "no-referrer" });
    if (answer.status === 401 || answer.status === 403) return "access";
    if (answer.status === 429 || answer.status >= 500) return "io";
    // Some say what is wrong in a text and call it a success.
    const image = answer.headers.get("content-type")?.startsWith("image/");
    return answer.ok && image ? new Uint8Array(await answer.arrayBuffer()) : "notThere";
  } catch {
    return "io";
  }
}

let service: ReturnType<typeof begin> | undefined;
/** One after the other, in the order that they came. */
let last: Promise<unknown> = Promise.resolve();

async function answer(id: number, request: string, web: System["web"] = new Map()) {
  if (!service) return;
  const { system, call } = await service;
  const { kind, bytes } = await call(request, web);
  if (system.wanted.size === 0) {
    post({ is: "reply", id, kind, bytes }, [bytes.buffer]);
    return;
  }
  // It cannot wait for the internet, so it is asked again once that is there.
  const wanted = [...system.wanted];
  void Promise.all(
    wanted.map(async (it) => {
      web.set(it, await get(it));
    }),
  ).then(() => {
    last = last.then(() => answer(id, request, web));
  });
}

self.onmessage = ({ data }: MessageEvent<ToWorker>) => {
  switch (data.do) {
    case "begin":
      service = begin(data.program).catch((error) => {
        console.error(error);
        post({ is: "fails" });
        return new Promise<never>(() => {});
      });
      break;
    case "call":
      last = last.then(() => answer(data.id, data.request));
      break;
    case "give":
      last = last.then(async () => {
        const chosen = (await service)?.system.folder("in");
        chosen?.inside.clear();
        for (const [path, file] of data.files) chosen?.give(path.split("/"), file);
      });
      break;
    case "catch-up":
      last = last.then(async () => (await service)?.catchUp());
      break;
  }
};
