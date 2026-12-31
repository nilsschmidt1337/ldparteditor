// Keeps the page itself on the device, so that it opens without a net. The library is kept by the page, see device.js.
// `build` puts in VERSION, which belongs to the content of all files, and FILES.
//
// Which version opens is up to the host, and to what is kept only if the host doesn't answer. All versions that may
// still be open are kept, so this file can serve each of them and a newer one never has to wait.
const KEPT = "page ";
const NAME = KEPT + VERSION;
/** How many milliseconds the host has to answer before the kept version opens. */
const PATIENCE = 3000;

addEventListener("install", (event) => {
  const files = FILES.map((file) => new Request(file, { cache: "no-cache" }));
  event.waitUntil(caches.open(NAME).then((kept) => kept.addAll(files)).then(() => skipWaiting()));
});

addEventListener("activate", (event) => event.waitUntil(clients.claim()));

addEventListener("fetch", (event) => {
  const { url, method, mode } = event.request;
  const path = url.startsWith(registration.scope) && url.slice(registration.scope.length).split(/[?#]/)[0];
  const file = path === "" ? "index.html" : path;
  if (method !== "GET" || !file) return;
  if (mode === "navigate") event.waitUntil(tidy());
  // The folder of a version is named after its content, so nothing in there ever changes.
  if (file.startsWith("page-")) event.respondWith(lasting(event.request, file));
  else if (FILES.includes(file)) event.respondWith(newest(event.request, file));
});

const lasting = async (request, file) => (await caches.match(file)) ?? fetch(request);

async function newest(request, file) {
  const late = new Promise((done) => setTimeout(done, PATIENCE));
  const answer = await Promise.race([fetch(request, { cache: "no-cache" }), late]).catch(() => {});
  return answer?.ok ? answer : ((await caches.match(file, { cacheName: NAME })) ?? fetch(request));
}

/** Throws away older versions, unless a page is open that may be one of them. */
async function tidy() {
  if ((await clients.matchAll({ includeUncontrolled: true })).length) return;
  const versions = (await caches.keys()).filter((name) => name.startsWith(KEPT));
  // They come in the order they were kept in. A later one belongs to a newer `sw.js` that is just beginning.
  await Promise.all(versions.slice(0, versions.indexOf(NAME)).map((name) => caches.delete(name)));
}
