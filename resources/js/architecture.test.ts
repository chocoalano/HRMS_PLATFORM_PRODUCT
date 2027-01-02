/** The frontend's layout and dependency rules from `docs/04_Architecture/Domain_Modular_Architecture.md`. */
import { readdirSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vite-plus/test';

/** The domains of the contract's target layout (§4), and what each holds. */
const DOMAINS = [
    'analytics',
    'approvals',
    'ats',
    'attendance',
    'cash-advance',
    'earned-wage',
    'employees',
    'integrations',
    'leave',
    'lms',
    'organization',
    'overtime',
    'payroll',
    'performance',
    'reimbursement',
    'statutory',
];
const PARTS = ['api', 'components', 'composables', 'pages', 'schemas', 'types'];

const root = 'resources/js';
const entries = (directory: string) =>
    readdirSync(`${root}/${directory}`)
        .filter((name) => !name.startsWith('.'))
        .sort();

const files = Object.entries(
    import.meta.glob<string>(['./**/*.{ts,vue}', '!./**/*.test.ts'], {
        query: '?raw',
        import: 'default',
        eager: true,
    }),
).map(([path, code]) => ({ path: path.slice(2), code }));

const under = (prefix: string) => files.filter((file) => file.path.startsWith(prefix));
const imports = (code: string) => [...code.matchAll(/(?:from|import\()\s*['"]([^'"]+)['"]/g)].map((found) => found[1]!);
const domainOf = (path: string) => /^domains\/([^/]+)\//.exec(path)?.[1];

describe('layout', () => {
    it('has the folders the contract names at the top', () => {
        expect(entries('.')).toEqual(['app.ts', 'architecture.test.ts', 'domains', 'pages', 'shared']);
        expect(entries('shared')).toEqual(['api', 'components', 'composables', 'lib', 'types']);
        expect(entries('shared/components')).toEqual(['feedback', 'layout', 'ui']);
        expect(entries('domains')).toEqual(DOMAINS);
    });

    it('gives every domain the same parts and nothing else', () => {
        for (const domain of DOMAINS) {
            expect(entries(`domains/${domain}`), domain).toEqual([...PARTS, 'index.ts'].sort());
        }
    });

    it('keeps in pages only the application’s own landing and error pages, and entries', () => {
        const own = ['Error.vue', 'Notifications.vue', 'Welcome.vue', 'Workspaces.vue'];
        const pages = readdirSync(`${root}/pages`, { recursive: true, encoding: 'utf8' }).filter(
            (path) => path.endsWith('.vue') && !own.includes(path),
        );

        expect(pages.length).toBeGreaterThan(0);
        expect(
            pages.filter((path) => !readFileSync(`${root}/pages/${path}`, 'utf8').includes("from '@/domains/")),
        ).toEqual([]);
    });
});

describe('dependencies', () => {
    it('keeps everything in shared, a domain or a page', () => {
        const elsewhere = files
            .map((file) => file.path)
            .filter((path) => !/^(app\.ts$|shared\/|domains\/|pages\/)/.test(path));

        expect(elsewhere).toEqual([]);
        expect(under('domains/').length).toBeGreaterThan(0);
    });

    it('lets shared code import no domain', () => {
        const broken = under('shared/')
            .filter((file) => imports(file.code).some((from) => from.startsWith('@/domains')))
            .map((file) => file.path);

        expect(under('shared/').length).toBeGreaterThan(0);
        expect(broken).toEqual([]);
    });

    it('lets a domain be imported only through its root or its pages', () => {
        const broken = files.flatMap((file) =>
            imports(file.code)
                .filter((from) => {
                    const [, domain, rest] = /^@\/domains\/([^/]+)(?:\/(.*))?$/.exec(from) ?? [];

                    return domain && domain !== domainOf(file.path) && rest && !rest.startsWith('pages/');
                })
                .map((from) => `${file.path} -> ${from}`),
        );

        expect(broken).toEqual([]);
    });

    it('keeps a domain’s addresses in its api module', () => {
        const broken = under('domains/')
            .filter((file) => !/^domains\/[^/]+\/api\//.test(file.path))
            .filter((file) => /['"`]\/(employee|profile|people)/.test(file.code))
            .map((file) => file.path);

        expect(broken).toEqual([]);
    });

    it('keeps the addresses no domain owns in shared/api', () => {
        const broken = files
            .filter((file) => !file.path.startsWith('shared/api/'))
            .filter((file) => /['"`]\/(workspaces?|login)\b/.test(file.code))
            .map((file) => file.path);

        expect(broken).toEqual([]);
    });

    // `resources/views/app.html` preloads `pages/<component>.vue`, which the build manifest must hold.
    it('has a .vue entry in pages for every page', () => {
        const entries = Object.keys(import.meta.glob('./pages/**/*'));

        expect(entries.filter((path) => !path.endsWith('.vue'))).toEqual([]);
    });
});

/**
 * Every control a person sees is a shadcn-vue component: the browser's own look and behave
 * differently on each machine. The elements may appear only inside `shared/components/ui`.
 */
describe('controls', () => {
    // A tag with no import is drawn as plain markup: `<Dialog>` becomes a closed, invisible `<dialog>`.
    it('imports every component a template names', () => {
        const builtIn = ['KeepAlive', 'Suspense', 'Teleport', 'Transition', 'TransitionGroup'];
        const missing = under('')
            .filter((file) => file.path.endsWith('.vue'))
            .flatMap(({ path, code }) => {
                const script = [...code.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/g)]
                    .map(([, body]) => body)
                    .join('');
                const template = code.slice(code.indexOf('\n<template>')).replace(/<!--[\s\S]*?-->/g, '');
                const named = new Set([...template.matchAll(/<([A-Z][A-Za-z0-9]*)/g)].map(([, name]) => name!));

                return [...named]
                    .filter((name) => !builtIn.includes(name) && !new RegExp(`\\b${name}\\b`).test(script))
                    .map((name) => `${path}: ${name}`);
            });

        expect(missing).toEqual([]);
    });

    const outside = files.filter(
        (file) => file.path.endsWith('.vue') && !file.path.startsWith('shared/components/ui/'),
    );
    const offending = (pattern: RegExp) =>
        outside.flatMap((file) => [...file.code.matchAll(pattern)].map((found) => `${file.path}: ${found[0]}`));

    it('writes no native control', () => {
        const elements =
            /<(select|option|optgroup|textarea|button|label|fieldset|legend|progress|meter|dialog|details|summary|table)(?=[\s/>])/g;

        expect(outside.length).toBeGreaterThan(0);
        expect(offending(elements)).toEqual([]);
        // A hidden input carries a value and shows nothing.
        expect(offending(/<input(?![^>]*type="hidden")(?=[\s/>])/g)).toEqual([]);
    });

    it('opens no picker or prompt of the browser’s own', () => {
        expect(offending(/type="(date|time|datetime-local|month|week|color|range|file|checkbox|radio)"/g)).toEqual([]);
        expect(offending(/window\.(alert|confirm|prompt)|NativeSelect/g)).toEqual([]);
        expect(entries('shared/components/ui')).not.toContain('native-select');
    });
});

describe('product name', () => {
    /** What a person reads: the code without comments. The product's name comes from `APP_NAME` (`appName`). */
    const withoutComments = (code: string) =>
        code
            .replace(/<!--[\s\S]*?-->/g, '')
            .replace(/\/\*[\s\S]*?\*\//g, '')
            .replace(/^\s*\/\/.*$/gm, '');

    it('writes it in no text a person reads', () => {
        const named = files
            .filter((file) => !file.path.startsWith('shared/components/ui/'))
            .filter((file) => /\bHRMS\b/.test(withoutComments(file.code)))
            .map((file) => file.path);

        expect(files.length).toBeGreaterThan(0);
        expect(named).toEqual([]);
    });
});
