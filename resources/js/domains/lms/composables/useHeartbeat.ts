import { onBeforeUnmount, onMounted, watch } from 'vue';

/** Someone who has not touched the page for this long, and has no video running, is not studying. */
const IDLE_AFTER = 5 * 60 * 1000;
/** The same for someone in a document viewer inside the page, whose clicks and scrolls it never hears. */
const READING_AFTER = 15 * 60 * 1000;

const TOUCHES = ['pointerdown', 'pointermove', 'keydown', 'wheel', 'touchstart', 'scroll'] as const;

interface Options {
    url: () => string | null;
    tenant: string;
    every: number;
    /** Whether a video is running, which counts without a touch. */
    playing: () => boolean;
    onSeconds: (url: string, seconds: number) => void;
}

/**
 * Tells the server that the lesson on screen is being studied: when it opens, then every
 * `every` seconds while the page is in view and the person is at it. The server counts the time by
 * its own clock, so this says nothing of how long.
 */
export function heartbeat(options: Options) {
    let timer: ReturnType<typeof setInterval> | undefined;
    let touched = Date.now();
    let stopped = false;

    const reading = () => document.activeElement?.tagName === 'IFRAME' && document.hasFocus();
    const present = () =>
        document.visibilityState === 'visible' &&
        (options.playing() || Date.now() - touched < (reading() ? READING_AFTER : IDLE_AFTER));

    async function beat(url: string | null) {
        if (!url || stopped) return;
        try {
            const response = await fetch(url, {
                method: 'POST',
                credentials: 'same-origin',
                keepalive: true,
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                    'X-CSRF-TOKEN': document.querySelector<HTMLMetaElement>('meta[name="csrf-token"]')?.content ?? '',
                },
                body: JSON.stringify({ tenant: options.tenant }),
            });
            // Signed out, moved to another company, or no longer enrolled: stop asking.
            if (response.status >= 400 && response.status < 500) stopped = true;
            if (!response.ok) return;
            const answer = (await response.json()) as { seconds?: number };
            if (typeof answer.seconds === 'number') options.onSeconds(url, answer.seconds);
        } catch {
            // Offline for a moment: the next beat tries again.
        }
    }

    const touch = () => {
        touched = Date.now();
    };

    return {
        async start() {
            for (const name of TOUCHES) window.addEventListener(name, touch, { passive: true });
            timer = setInterval(() => present() && void beat(options.url()), options.every * 1000);
            await beat(options.url());
        },
        /** Leaving a lesson counts its last stretch before the next one is opened. */
        async move(url: string | null, before: string | null) {
            if (before && present()) await beat(before);
            touch();
            stopped = false;
            await beat(url);
        },
        stop() {
            clearInterval(timer);
            for (const name of TOUCHES) window.removeEventListener(name, touch);
            if (present()) void beat(options.url());
        },
    };
}

export function useHeartbeat(options: Options) {
    let running: ReturnType<typeof heartbeat> | undefined;
    // The address is read before the page is gone, which the last beat needs.
    let last = options.url();

    onMounted(() => {
        running = heartbeat({ ...options, url: () => last });
        void running.start();
    });
    watch(options.url, (url, before) => {
        last = url;
        void running?.move(url, before);
    });
    onBeforeUnmount(() => running?.stop());
}
