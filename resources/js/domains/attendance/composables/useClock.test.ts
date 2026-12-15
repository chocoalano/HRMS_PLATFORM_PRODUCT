import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { useClock } from './useClock';

const sent = vi.hoisted(() => [] as Record<string, unknown>[]);
const locate = vi.hoisted(() => vi.fn());

vi.mock('./useLocation', () => ({ locate }));
vi.mock('@inertiajs/vue3', async () => {
    const { reactive } = await import('vue');

    return {
        useForm: (initial: Record<string, unknown>) => {
            const form: Record<string, unknown> = reactive({
                ...initial,
                processing: false,
                errors: {},
                clearErrors: () => {},
                reset: () => {},
                post: () => sent.push({ latitude: form.latitude, longitude: form.longitude }),
            });

            return form;
        },
    };
});

const office = { latitude: -6.175392, longitude: 106.827153, accuracy: 10 };
const home = { latitude: -6.3, longitude: 106.9, accuracy: 10 };

describe('clocking', () => {
    beforeEach(() => {
        sent.length = 0;
        locate.mockReset();
    });

    it('sends where the device is now, not where it was when the page opened', async () => {
        locate.mockResolvedValueOnce(office).mockResolvedValueOnce(home);
        const clock = useClock('tenant-1');
        await clock.readPosition();
        clock.picture(new File(['x'], 'selfie.jpg'));

        await clock.send('out', () => {});

        expect(sent).toEqual([{ latitude: home.latitude, longitude: home.longitude }]);
    });

    it('sends nothing when the position can no longer be read', async () => {
        locate.mockResolvedValueOnce(office).mockRejectedValueOnce(new Error('Izin lokasi ditolak.'));
        const clock = useClock('tenant-1');
        await clock.readPosition();
        clock.picture(new File(['x'], 'selfie.jpg'));

        await clock.send('out', () => {});

        expect(sent).toEqual([]);
        expect(clock.fixError.value).toBe('Izin lokasi ditolak.');
    });
});
