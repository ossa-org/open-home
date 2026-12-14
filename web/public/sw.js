const SHELL = "shell-1";
const LIVE = ["/api/", "/plugins/", "/metrics", "/health"];

const keep = async (request, response) => {
  if (response.ok) {
    const cache = await caches.open(SHELL);
    await cache.put(request, response.clone());
  }
  return response;
};

self.addEventListener("install", (event) => {
  event.waitUntil(
    caches
      .open(SHELL)
      .then((cache) => cache.add("/"))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((names) => Promise.all(names.filter((name) => name !== SHELL).map((name) => caches.delete(name))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener("fetch", (event) => {
  const { request } = event;
  const url = new URL(request.url);
  const isLive = LIVE.some((path) => url.pathname.startsWith(path));
  if (request.method !== "GET" || url.origin !== self.location.origin || isLive) {
    return;
  }
  if (request.mode === "navigate") {
    event.respondWith(
      fetch(request)
        .then((response) => keep("/", response))
        .catch(() => caches.match("/")),
    );
    return;
  }
  event.respondWith(
    caches
      .match(request)
      .then((kept) => kept ?? fetch(request).then((response) => keep(request, response))),
  );
});
