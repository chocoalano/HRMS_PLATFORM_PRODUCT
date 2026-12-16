import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import vue from '@vitejs/plugin-vue';
import laravel from 'laravel-vite-plugin';
import { networkInterfaces } from 'node:os';

import { defineConfig, lazyPlugins, loadEnv } from 'vite-plus';

// Browsers must reach Vite at the host they use for the app, not at 0.0.0.0. APP_URL names that host only while it is
// still an address of this computer: a stale LAN address (DHCP gave another) would point every asset at nothing.
const appUrl = new URL(loadEnv(process.env.NODE_ENV ?? 'development', process.cwd(), '').APP_URL ?? 'http://localhost');
const ownAddresses = new Set(
    Object.values(networkInterfaces())
        .flat()
        .map((entry) => entry?.address),
);
const appHost = ownAddresses.has(appUrl.hostname) ? appUrl.hostname : 'localhost';
const appOrigin = appUrl.origin;

export default defineConfig({
    lint: {
        ignorePatterns: ['public/**', 'bootstrap/ssr/**', 'storage/**', 'target/**'],
        // `vue-tsc` type-checks (`npm run types:check`): the lint's own checker cannot read `.vue` files.
        options: { denyWarnings: true, typeAware: true, typeCheck: false },
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        ignorePatterns: ['**/*.md', 'resources/views/**'],
    },
    plugins: lazyPlugins(() => [
        laravel({
            input: 'resources/js/app.ts',
            refresh: ['resources/views/**'],
            // The Rust server uses HTTP by default.
            detectTls: false,
        }),
        inertia(),
        vue({
            template: {
                // Leave asset URLs in templates as written, so `/images/..` is served from `public/`.
                transformAssetUrls: { base: null, includeAbsolute: false },
            },
        }),
        tailwindcss(),
    ]),
    server: {
        host: '0.0.0.0',
        port: 5173,
        strictPort: true,
        // Names the real address in the hot file and in the <link> CSS tag, instead of 0.0.0.0.
        origin: `http://${appHost}:5173`,
        // Setting `origin` makes laravel-vite-plugin drop its default CORS list, so the app's own origin is allowed here.
        cors: {
            origin: [appOrigin, /^https?:\/\/(?:[^:]+\.)?localhost(?::\d+)?$/, /^https?:\/\/127\.0\.0\.1(?::\d+)?$/],
        },
        // The app writes to storage/ and Cargo to target/: neither is a change to the frontend.
        watch: { ignored: ['**/storage/**', '**/target/**'] },
    },
});
