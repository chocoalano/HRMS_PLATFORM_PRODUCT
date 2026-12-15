/**
 * Keeps the attendance page and what it loaded on the device, so it opens with no connection. Only
 * in a built application: the development server's files are not worth keeping.
 */
export function useOfflinePage() {
    if (!import.meta.env.PROD || !('serviceWorker' in navigator)) {
        return;
    }
    void navigator.serviceWorker
        .register('/sw.js')
        .then(() => navigator.serviceWorker.ready)
        .then((registration) => {
            const built = performance
                .getEntriesByType('resource')
                .map((entry) => entry.name)
                .filter((name) => new URL(name).pathname.startsWith('/build/'));
            registration.active?.postMessage({ type: 'keep', urls: ['/attendance', ...built] });
        })
        // Without it the page still works while connected.
        .catch(() => undefined);
}
