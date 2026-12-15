import { useForm } from '@inertiajs/vue3';
import { ref } from 'vue';

import { attendanceRoutes } from '../api/routes';
import type { KeptPunch } from './punchStore';
import { locate, type Fix } from './useLocation';

/** One clock-in or clock-out: where the device is, the picture just taken, and sending both. */
export function useClock(tenant: string) {
    const fix = ref<Fix | null>(null);
    const fixError = ref<string | null>(null);
    const locating = ref(false);

    const form = useForm({
        tenant,
        latitude: '' as number | '',
        longitude: '' as number | '',
        accuracy: '' as number | '',
        selfie: null as File | null,
        reason: '',
        client_key: '',
        device_at: '',
    });

    async function readPosition() {
        locating.value = true;
        fixError.value = null;
        try {
            fix.value = await locate();
        } catch (error) {
            fix.value = null;
            fixError.value = error instanceof Error ? error.message : 'Lokasi belum bisa dibaca.';
        } finally {
            locating.value = false;
        }
    }

    /** A new picture is a new punch. Sending the same one again is the same punch. */
    function picture(file: File | null) {
        form.selfie = file;
        form.client_key = file ? crypto.randomUUID() : '';
        form.clearErrors();
    }

    /**
     * Reads the position again first: a page left open would otherwise send where it was opened.
     * With no connection the punch is handed to `later` instead.
     */
    async function send(
        direction: 'in' | 'out',
        done: () => void,
        later?: (punch: Omit<KeptPunch, 'owner'>) => Promise<void>,
    ) {
        if (locating.value || !form.selfie) {
            return;
        }
        await readPosition();
        if (!fix.value) {
            return;
        }
        form.latitude = fix.value.latitude;
        form.longitude = fix.value.longitude;
        form.accuracy = Math.round(fix.value.accuracy);
        form.device_at = new Date().toISOString();
        const finish = () => {
            form.reset();
            done();
        };
        const punch = {
            key: form.client_key,
            tenant,
            direction,
            latitude: fix.value.latitude,
            longitude: fix.value.longitude,
            accuracy: Math.round(fix.value.accuracy),
            selfie: form.selfie,
            reason: form.reason,
            device_at: form.device_at,
            error: null,
        };
        const keep = later && (() => later(punch).then(finish));
        if (keep && navigator.onLine === false) {
            await keep();

            return;
        }
        form.post(direction === 'in' ? attendanceRoutes.clockIn : attendanceRoutes.clockOut, {
            preserveScroll: true,
            onSuccess: finish,
            onNetworkError: () => {
                void keep?.();

                return !keep;
            },
        });
    }

    return { form, fix, fixError, locating, readPosition, picture, send };
}
