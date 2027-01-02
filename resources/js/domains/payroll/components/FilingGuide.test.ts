/** The guide to filing says what the application is and is not by the name the server gives it. */
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import FilingGuide from './FilingGuide.vue';

vi.mock('@inertiajs/vue3', () => ({ usePage: () => ({ props: { appName: 'Acme' } }) }));

describe('the guide to filing', () => {
    it('names the application as configured, and never by a fixed name', async () => {
        const html = await renderToString(createSSRApp({ render: () => h(FilingGuide) }));
        const text = html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' ');

        expect(text).toContain('Acme tidak terhubung ke DJP');
        expect(text).toContain('Di Acme');
        expect(text).not.toContain('HRMS');
        expect(text).not.toContain('{app}');
    });
});
