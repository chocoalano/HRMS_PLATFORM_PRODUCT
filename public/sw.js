// Lets the attendance page open with no connection, so that a punch can still be kept on the device.
// Only that page and the built files are cached; the page is dropped when the person signs out or
// changes tenant.
const CACHE = 'absensi-v1';
const PAGE = '/attendance';

self.addEventListener('install', () => self.skipWaiting());

self.addEventListener('activate', (event) => {
    event.waitUntil(
        caches
            .keys()
            .then((names) => Promise.all(names.filter((name) => name !== CACHE).map((name) => caches.delete(name))))
            .then(() => self.clients.claim()),
    );
});

/** The page asks for what it already loaded to be kept, since that happened before this took over. */
self.addEventListener('message', (event) => {
    if (event.data?.type !== 'keep') {
        return;
    }
    event.waitUntil(
        caches
            .open(CACHE)
            .then((cache) =>
                Promise.all(
                    event.data.urls.map((url) =>
                        fetch(url, { credentials: 'same-origin' }).then((response) =>
                            response.ok && !response.redirected ? cache.put(url, response) : undefined,
                        ),
                    ),
                ),
            ),
    );
});

async function built(request) {
    const cache = await caches.open(CACHE);
    const kept = await cache.match(request);
    if (kept) {
        return kept;
    }
    const response = await fetch(request);
    if (response.ok) {
        await cache.put(request, response.clone());
    }

    return response;
}

async function page(request) {
    const cache = await caches.open(CACHE);
    try {
        const response = await fetch(request);
        if (response.ok && !response.redirected) {
            await cache.put(PAGE, response.clone());
        } else {
            await cache.delete(PAGE);
        }

        return response;
    } catch (error) {
        const kept = await cache.match(PAGE);
        if (kept) {
            return kept;
        }
        throw error;
    }
}

self.addEventListener('fetch', (event) => {
    const { request } = event;
    const url = new URL(request.url);
    if (url.origin !== self.location.origin) {
        return;
    }
    if (request.method === 'POST' && (url.pathname.endsWith('/logout') || url.pathname === '/workspace')) {
        event.waitUntil(caches.open(CACHE).then((cache) => cache.delete(PAGE)));
    } else if (request.method === 'GET' && url.pathname.startsWith('/build/')) {
        event.respondWith(built(request));
    } else if (request.mode === 'navigate' && url.pathname === PAGE) {
        event.respondWith(page(request));
    }
});
