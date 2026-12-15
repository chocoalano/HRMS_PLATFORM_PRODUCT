import { describe, expect, it } from 'vite-plus/test';

import { wayOut } from './error-page';

const user = { name: 'Sari', email: 'sari@example.test' };
const tenant = { name: 'Maju Jaya', slug: 'maju-jaya' };

describe('wayOut', () => {
    // A tenant that isn't ready answers 503 on every page that needs it, the dashboard included.
    it('leads someone without an active organisation to choose one, or to sign out', () => {
        expect(wayOut({ user, tenant: null })).toEqual({
            href: '/workspaces',
            label: 'Pilih organisasi',
            signOut: true,
        });
    });

    it('leads someone working in an organisation back to its dashboard', () => {
        expect(wayOut({ user, tenant })).toEqual({ href: '/dashboard', label: 'Kembali ke Dasbor', signOut: false });
    });

    it('leads a guest to the front page', () => {
        const front = { href: '/', label: 'Ke halaman depan', signOut: false };

        expect(wayOut({ user: null, tenant: null })).toEqual(front);
        expect(wayOut(undefined)).toEqual(front);
    });
});
