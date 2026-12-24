/** Keeps the page itself, so that it also opens without a network. The build
 * fills in the files and their version. */

const FILES = ["__FILES__"];
const KIND = "cornera-studio-";
const NAME = `${KIND}__VERSION__`;

async function keep() {
  const cache = await caches.open(NAME);
  await cache.addAll(FILES.map((it) => new Request(it, { cache: "no-cache" })));
  await self.skipWaiting();
}

async function forgetOlder() {
  const names = await caches.keys();
  const old = names.filter((it) => it.startsWith(KIND) && it !== NAME);
  await Promise.all(old.map((it) => caches.delete(it)));
}

async function answer(request) {
  const cache = await caches.open(NAME);
  return (await cache.match(request, { ignoreSearch: true })) ?? fetch(request);
}

self.addEventListener("install", (event) => event.waitUntil(keep()));
self.addEventListener("activate", (event) => event.waitUntil(forgetOlder()));
self.addEventListener("fetch", (event) => {
  const { request } = event;
  if (request.method === "GET" && request.url.startsWith(self.registration.scope)) {
    event.respondWith(answer(request));
  }
});
