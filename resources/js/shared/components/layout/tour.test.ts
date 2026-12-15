/** Every page can be toured, and every step points at something the page draws. */
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import PageHeader from './PageHeader.vue';

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent } = await import('vue');

    return {
        Head: defineComponent({ setup: () => () => null }),
        Link: defineComponent({ setup: () => () => null }),
        usePage: () => ({ flash: {}, props: {} }),
    };
});

const root = resolve(__dirname, '../../..');

const vueFiles = (folder: string): string[] =>
    readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
        const path = join(folder, entry.name);

        return entry.isDirectory() ? vueFiles(path) : path.endsWith('.vue') ? [path] : [];
    });

const pages = [join(root, 'pages'), ...readdirSync(join(root, 'domains')).map((d) => join(root, 'domains', d, 'pages'))]
    .filter((folder) => existsSync(folder))
    .flatMap(vueFiles)
    .filter((file) => readFileSync(file, 'utf8').includes('<PageHeader'));

/** The page and the components it is built of, as one text. */
function drawn(file: string, seen = new Set<string>()): string {
    if (seen.has(file) || file.includes('/components/ui/')) {
        return '';
    }
    seen.add(file);
    const source = readFileSync(file, 'utf8');
    const imports = [...source.matchAll(/from '((?:@\/|\.)[^']+\.vue)'/g)].map(([, path]) =>
        path.startsWith('@/') ? join(root, path.slice(2)) : resolve(dirname(file), path),
    );

    return source + imports.map((path) => drawn(path, seen)).join('');
}

/** Drawn around every page, by the header and the layout. */
const everywhere = ['judul', 'panduan', 'menu'];

describe('page tours', () => {
    it('finds the pages to check', () => {
        expect(pages.length).toBeGreaterThan(20);
    });

    it.each(pages.map((file) => [relative(root, file), file]))('%s', (_, file) => {
        const source = readFileSync(file, 'utf8');
        const targets = [...source.matchAll(/target: '([a-z-]+)'/g)].map(([, target]) => target);
        const marked = drawn(file);

        expect(source).toContain('tour: [');
        expect(targets.length).toBeGreaterThan(0);
        for (const target of targets) {
            expect(everywhere.includes(target) || marked.includes(`data-tour="${target}"`), target).toBe(true);
        }
    });

    it('gives each page a name of its own, so that one seen tour does not hide another', () => {
        const names = pages.flatMap((file) =>
            [...readFileSync(file, 'utf8').matchAll(/const guide = [^;]*?id: '([a-z-]+)'/g)].map(([, id]) => id),
        );

        expect(names).toHaveLength(pages.length);
        expect(new Set(names).size).toBe(names.length);
    });

    it('can be asked for again from the guide box', async () => {
        const guide = { id: 'x', steps: ['Satu.'], tour: [{ target: 'judul', title: 'A', text: 'B' }] };
        const draw = (value: {
            id: string;
            steps: string[];
            tour?: { target: string; title: string; text: string }[];
        }) => renderToString(createSSRApp({ render: () => h(PageHeader, { title: 'T', guide: value }) }));

        expect(await draw(guide)).toContain('Tur halaman ini');
        expect(await draw({ id: 'x', steps: ['Satu.'] })).not.toContain('Tur halaman ini');
    });
});
