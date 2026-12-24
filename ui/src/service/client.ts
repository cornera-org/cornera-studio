/**
 * The way to the service: inside of the app through Tauri, and in an ordinary
 * browser through the server of `just web`.
 */

import type { ReplyTo } from "./replies.ts";
import type { Event, Request, Error as ServiceError } from "./types.ts";

/** What the service refused, and why. */
export class Refusal extends Error {
  constructor(readonly reason: ServiceError) {
    super(reason.kind);
  }
}

export function reasonOf(error: unknown): ServiceError {
  return error instanceof Refusal ? error.reason : { kind: "request", detail: String(error) };
}

interface Host {
  call(request: string): Promise<unknown>;
  listen(handler: (event: Event) => void): void;
  /** Lets people choose files or folders. Nothing if they changed their mind. */
  pick(what: { folder?: boolean; extensions?: string[] }): Promise<string[]>;
  saveAs(name: string): Promise<string | null>;
  /** Shows a page in the browser. */
  browse(url: string): Promise<unknown>;
  /** Files that are dragged into the window. */
  onDrop(handler: (what: { over: boolean; paths?: string[] }) => void): () => void;
}

const inApp = "__TAURI_INTERNALS__" in globalThis;

async function app(): Promise<Host> {
  const [core, event, webview, dialog] = await Promise.all([
    import("@tauri-apps/api/core"),
    import("@tauri-apps/api/event"),
    import("@tauri-apps/api/webview"),
    import("@tauri-apps/plugin-dialog"),
  ]);
  return {
    call: (request) => core.invoke("call", { request }),
    listen: (handler) => void event.listen<Event>("studio", (it) => handler(it.payload)),
    async pick({ folder, extensions }) {
      const filters = extensions ? [{ name: "Recordings", extensions }] : undefined;
      const found = await dialog.open({ directory: folder, multiple: true, filters });
      return found ?? [];
    },
    saveAs: (name) => dialog.save({ defaultPath: name }),
    browse: (url) => core.invoke("plugin:opener|open_url", { url }),
    onDrop(handler) {
      const stop = webview.getCurrentWebview().onDragDropEvent(({ payload }) => {
        if (payload.type === "drop") handler({ over: false, paths: payload.paths });
        else handler({ over: payload.type !== "leave" });
      });
      return () => void stop.then((it) => it());
    },
  };
}

function browser(): Host {
  return {
    async call(request) {
      const answer = await fetch("/call", { method: "POST", body: request });
      if (!answer.ok) throw await answer.json();
      const binary = answer.headers.get("content-type") === "application/octet-stream";
      return binary ? answer.arrayBuffer() : answer.json();
    },
    listen(handler) {
      new EventSource("/events").onmessage = (it) => handler(JSON.parse(it.data));
    },
    async pick() {
      const path = window.prompt("Path");
      return path ? [path] : [];
    },
    saveAs: async (name) => window.prompt("Path", name),
    browse: async (url) => window.open(url, "_blank", "noreferrer"),
    onDrop: () => () => {},
  };
}

const host = inApp ? app() : Promise.resolve(browser());

export async function ask<R extends Request>(request: R): Promise<ReplyTo<R>> {
  try {
    return (await (await host).call(JSON.stringify(request))) as ReplyTo<R>;
  } catch (error) {
    const known = typeof error === "object" && error !== null && "kind" in error;
    throw known ? new Refusal(error as ServiceError) : error;
  }
}

export function listen(handler: (event: Event) => void) {
  void host.then((it) => it.listen(handler));
}

export async function pick(what: Parameters<Host["pick"]>[0]) {
  return (await host).pick(what);
}

export async function saveAs(name: string) {
  return (await host).saveAs(name);
}

export async function browse(url: string) {
  return (await host).browse(url);
}

export function onDrop(handler: Parameters<Host["onDrop"]>[0]): () => void {
  const stop = host.then((it) => it.onDrop(handler));
  return () => void stop.then((it) => it());
}
