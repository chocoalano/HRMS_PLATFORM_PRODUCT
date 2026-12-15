import { router } from '@inertiajs/vue3';

import { attendanceRoutes } from '../api/routes';
import type { KeptPunch } from './punchStore';
import type { Sent } from './useKeptPunches';

/** Sends one kept punch the same way the form does, marked as kept offline. */
export function sendKeptPunch(punch: KeptPunch): Promise<Sent> {
    return new Promise((resolve) => {
        const unreachable = () => {
            resolve('offline');

            return false;
        };
        router.post(
            punch.direction === 'in' ? attendanceRoutes.clockIn : attendanceRoutes.clockOut,
            {
                tenant: punch.tenant,
                latitude: punch.latitude,
                longitude: punch.longitude,
                accuracy: punch.accuracy,
                selfie: new File([punch.selfie], 'selfie.jpg', { type: punch.selfie.type || 'image/jpeg' }),
                reason: punch.reason,
                client_key: punch.key,
                device_at: punch.device_at,
                offline: 1,
            },
            {
                preserveScroll: true,
                preserveState: true,
                // A sign-in page is a success to the router; only our own page means it was taken.
                onSuccess: (page) => resolve(page.component === 'attendance/Index' ? 'sent' : 'offline'),
                onError: (errors) => resolve({ error: Object.values(errors)[0] ?? 'Ditolak server.' }),
                onNetworkError: unreachable,
                onHttpException: unreachable,
                onFinish: () => resolve('offline'),
            },
        );
    });
}
