import { describe, expect, it, vi } from 'vite-plus/test';

import { useAppName } from './useAppName';

const inertia = vi.hoisted(() => ({ appName: 'Acme' }));

vi.mock('@inertiajs/vue3', () => ({ usePage: () => ({ props: inertia }) }));

describe('the product name', () => {
    it('is the one the server configures, wherever text keeps a place for it', () => {
        const { appName, nameApp } = useAppName();

        expect(appName.value).toBe('Acme');
        expect(nameApp('{app} tidak menghitung; kirim ke {app}.')).toBe('Acme tidak menghitung; kirim ke Acme.');
        expect(nameApp('Tanpa nama.')).toBe('Tanpa nama.');
    });
});
