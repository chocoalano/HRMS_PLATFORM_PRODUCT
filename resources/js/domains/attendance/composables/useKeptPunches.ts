import { computed, ref } from 'vue';

import type { KeptPunch, PunchStore } from './punchStore';

/** What became of one sent: taken, refused for a reason, or not reachable now. */
export type Sent = 'sent' | 'offline' | { error: string };

/** One person's punches waiting on this device. */
export function useKeptPunches(owner: string, store: PunchStore, send: (punch: KeptPunch) => Promise<Sent>) {
    const waiting = ref<KeptPunch[]>([]);
    const sending = ref(false);

    async function load() {
        const all = await store.all();
        waiting.value = all
            .filter((one) => one.owner === owner)
            .sort((a, b) => Date.parse(a.device_at) - Date.parse(b.device_at));
    }

    async function keep(punch: KeptPunch) {
        await store.put(punch);
        await load();
    }

    async function discard(key: string) {
        await store.remove(key);
        await load();
    }

    /** In the order they were made, so that leaving never arrives before coming. */
    async function flush() {
        if (sending.value) {
            return;
        }
        sending.value = true;
        try {
            await load();
            for (const punch of waiting.value) {
                const sent = await send(punch);
                if (sent === 'offline') {
                    break;
                }
                await (sent === 'sent' ? store.remove(punch.key) : store.put({ ...punch, error: sent.error }));
            }
        } finally {
            await load();
            sending.value = false;
        }
    }

    /** What comes after what is already waiting, since the server has not seen it yet. */
    const after = computed(() => {
        const last = waiting.value.filter((one) => !one.error).at(-1);

        return last ? (last.direction === 'in' ? 'out' : 'in') : null;
    });

    return { waiting, sending, after, load, keep, discard, flush };
}
