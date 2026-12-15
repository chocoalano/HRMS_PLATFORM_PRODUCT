import { describe, expect, it } from 'vite-plus/test';

import type { KeptPunch, PunchStore } from './punchStore';
import { useKeptPunches, type Sent } from './useKeptPunches';

function memory(): PunchStore {
    const kept = new Map<string, KeptPunch>();

    return {
        all: async () => [...kept.values()].map((one) => ({ ...one })),
        put: async (punch) => {
            kept.set(punch.key, { ...punch });
        },
        remove: async (key) => {
            kept.delete(key);
        },
    };
}

const punch = (key: string, time: string, owner = 'tenant:andi'): KeptPunch => ({
    key,
    owner,
    tenant: 'tenant',
    direction: 'in',
    latitude: 0,
    longitude: 0,
    accuracy: 10,
    selfie: new Blob(['x']),
    reason: '',
    device_at: `2026-12-14T${time}:00+07:00`,
    error: null,
});

describe('punches kept on the device', () => {
    it('sends them oldest first, only as the account that made them', async () => {
        const sent: string[] = [];
        const queue = useKeptPunches('tenant:andi', memory(), async (one) => {
            sent.push(one.key);

            return 'sent';
        });
        await queue.keep(punch('later', '17:00'));
        await queue.keep(punch('earlier', '08:00'));
        await queue.keep(punch('other', '07:00', 'tenant:sari'));

        await queue.flush();

        expect(sent).toEqual(['earlier', 'later']);
        expect(queue.waiting.value).toEqual([]);
    });

    it('keeps what was refused with the reason, and stops when there is no connection', async () => {
        const outcomes: Record<string, Sent> = { a: { error: 'Sudah lewat 72 jam.' }, b: 'offline', c: 'sent' };
        const sent: string[] = [];
        const queue = useKeptPunches('tenant:andi', memory(), async (one) => {
            sent.push(one.key);

            return outcomes[one.key] as Sent;
        });
        await queue.keep(punch('a', '08:00'));
        await queue.keep(punch('b', '12:00'));
        await queue.keep(punch('c', '17:00'));

        await queue.flush();

        expect(sent).toEqual(['a', 'b']);
        expect(queue.waiting.value.map((one) => [one.key, one.error])).toEqual([
            ['a', 'Sudah lewat 72 jam.'],
            ['b', null],
            ['c', null],
        ]);
    });
});
