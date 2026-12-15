import { sharedRoutes } from '@/shared/api/routes';
import type { Auth } from '@/shared/types';

export type WayOut = {
    href: string;
    label: string;
    /** Whether signing out is offered as well, for someone with nowhere else to go. */
    signOut: boolean;
};

/** Where an error page leads. `auth` is absent when the shared props failed to resolve. */
export function wayOut(auth: Pick<Auth, 'user' | 'tenant'> | undefined): WayOut {
    if (!auth?.user) {
        return { href: '/', label: 'Ke halaman depan', signOut: false };
    }
    // With no active organisation the dashboard would only fail again, so another one is offered.
    if (!auth.tenant) {
        return { href: sharedRoutes.workspaces, label: 'Pilih organisasi', signOut: true };
    }

    return { href: '/dashboard', label: 'Kembali ke Dasbor', signOut: false };
}
