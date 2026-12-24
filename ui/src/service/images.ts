import type { Place, Square } from "../plot/ground.ts";
import { ask, reasonOf } from "./client.ts";
import type { Imagery } from "./types.ts";

/** Images that are kept in memory: more than any screen shows at once. */
const ROOM = 400;
/** Servers are shared with everybody else. */
const AT_ONCE = 6;
/** Before it is tried again without a network, in milliseconds. */
const PAUSE = 20_000;

/** Null is one that is not there. */
const images = new Map<string, ImageBitmap | null>();
/** The last ones in the map are the first ones to get. */
const wanted = new Map<string, [source: string, square: Square]>();
const coming = new Set<string>();
const places = new Map<string, Promise<Imagery>>();
const listeners = new Set<() => void>();

function keep(key: string, image: ImageBitmap | null) {
  images.set(key, image);
  for (const old of images.keys()) {
    if (images.size <= ROOM) break;
    images.delete(old);
  }
}

async function get(key: string, source: string, square: Square) {
  coming.add(key);
  try {
    const bytes = await ask({ do: "image", source, square });
    keep(key, await createImageBitmap(new Blob([bytes])));
  } catch (error) {
    keep(key, null);
    if (reasonOf(error).kind === "device") {
      window.setTimeout(() => images.delete(key) && tell(), PAUSE);
    }
  }
  coming.delete(key);
  next();
  tell();
}

function tell() {
  for (const listener of listeners) listener();
}

function next() {
  while (coming.size < AT_ONCE) {
    const last = [...wanted].at(-1);
    if (!last) return;
    const [key, [source, square]] = last;
    wanted.delete(key);
    void get(key, source, square);
  }
}

/** An image, if it is there. With `need` it comes later: listen for it. */
export function imageOf(
  source: string,
  square: Square,
  need: boolean,
): ImageBitmap | null | undefined {
  const key = `${source}/${square.z}/${square.x}/${square.y}`;
  const image = images.get(key);
  if (image !== undefined) {
    // The last ones in the map are the last ones that were used.
    images.delete(key);
    images.set(key, image);
  } else if (need && !coming.has(key)) {
    wanted.delete(key);
    wanted.set(key, [source, square]);
    for (const old of wanted.keys()) {
      // Those that nobody asked for again are out of sight by now.
      if (wanted.size <= ROOM / 2) break;
      wanted.delete(old);
    }
    queueMicrotask(next);
  }
  return image;
}

export function onImages(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** The server for a place. All of a track has the same one. */
export function imageryAt([lat, lon]: Place): Promise<Imagery> {
  const key = `${lat.toFixed(2)}/${lon.toFixed(2)}`;
  const known = places.get(key);
  if (known) return known;
  const found = ask({ do: "find_imagery", lat, lon });
  places.set(key, found);
  found.catch(() => window.setTimeout(() => places.delete(key), PAUSE));
  return found;
}

/** After there is another key: other servers may be there now. */
export function forgetPlaces() {
  places.clear();
}
