/** A secret is taken in and never shown again; a variable is shown by name, with the rule for its name. */
import { describe, expect, it } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { SecretRules } from '../types';
import SecretRefField from './SecretRefField.vue';

const rules: SecretRules = {
    env_prefix: 'HRMS_INTEGRATION_',
    min_length: 24,
    max_length: 200,
    max_patterns: 20,
    max_subscriptions: 20,
};

async function render(props: Record<string, unknown> = {}) {
    const html = await renderToString(
        createSSRApp({
            render: () => h(SecretRefField, { id: 'secret', mode: 'sealed', modelValue: '', rules, ...props }),
        }),
    );

    return {
        html: html.replace(/<!--.*?-->/g, ''),
        text: html
            .replace(/<!--.*?-->/g, '')
            .replace(/<[^>]+>/g, ' ')
            .replace(/\s+/g, ' '),
    };
}

describe('the secret of a subscription', () => {
    it('is typed in a field that hides it, and says how long it has to be', async () => {
        const page = await render();

        expect(page.html).toContain('type="password"');
        expect(page.text).toContain('paling sedikit 24 karakter');
    });

    it('never comes back once it is saved: a sealed one is only said to be kept', async () => {
        const page = await render({ saved: { kind: 'sealed', reference: null } });

        expect(page.text).toContain('Rahasia tersimpan terenkripsi');
        expect(page.text).toContain('tidak ditampilkan lagi');
        expect(page.html).not.toMatch(/<input[^>]*value="[^"]+"/);
    });

    it('is shown by the name of its variable when it is one, with the rule for the name', async () => {
        const page = await render({
            mode: 'env',
            modelValue: '',
            saved: { kind: 'env', reference: 'env:HRMS_INTEGRATION_ERP' },
        });

        expect(page.text).toContain('env:HRMS_INTEGRATION_ERP');
        expect(page.text).toContain('berawalan HRMS_INTEGRATION_');
        expect(page.html).toContain('type="text"');
    });

    it('offers the two ways to keep it, and says that rotating it keeps the old one signing for a day', async () => {
        const page = await render({ rotating: true });

        expect(page.text).toContain('Simpan rahasia terenkripsi');
        expect(page.text).toContain('Pakai variabel lingkungan');
        expect(page.text).toContain('24 jam');
    });

    it('says what is wrong with it beside the field', async () => {
        const page = await render({ error: 'Rahasia paling sedikit 24 karakter.' });

        expect(page.html).toContain('aria-invalid="true"');
        expect(page.text).toContain('Rahasia paling sedikit 24 karakter.');
    });
});
