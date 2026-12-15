import '../css/app.css';
import type { PageProps } from '@/shared/types';
import { createInertiaApp, router } from '@inertiajs/vue3';
import { resolvePageComponent } from 'laravel-vite-plugin/inertia-helpers';
import type { DefineComponent } from 'vue';

import { watchTheme } from '@/shared/composables/useTheme';
import AppLayout from '@/shared/components/layout/AppLayout.vue';

/**
 * The server asks for every page to be encrypted in the history, which needs Web Crypto: browsers
 * offer it only over HTTPS and on localhost. Without it Inertia waits for a key that never comes and
 * no later page is shown, so on plain http elsewhere the pages stay in the history unencrypted.
 */
function keepHistoryUnencrypted() {
    const initial = document.querySelector('script[data-page="app"][type="application/json"]');
    if (initial?.textContent) {
        initial.textContent = JSON.stringify({ ...JSON.parse(initial.textContent), encryptHistory: false });
    }
    router.on('beforeUpdate', (event) => {
        event.detail.page.encryptHistory = false;
    });
}

if (typeof window !== 'undefined' && typeof window.crypto?.subtle === 'undefined') {
    keepHistoryUnencrypted();
}

void createInertiaApp({
    // A page of a domain has a one-line entry in `pages/`, under the name the server renders.
    resolve: (name) =>
        resolvePageComponent(`./pages/${name}.vue`, import.meta.glob<DefineComponent>('./pages/**/*.vue')),
    // Pages before a tenant is chosen stand alone; an error page keeps the shell while one is active.
    layout: (name, page) => {
        if (name === 'Welcome' || name === 'Workspaces') {
            return undefined;
        }
        if (name === 'Error' && !(page.props as Partial<PageProps>).auth?.tenant) {
            return undefined;
        }

        return AppLayout;
    },
    serverHead: true,
    progress: {
        color: 'var(--primary)',
    },
});

if (typeof document !== 'undefined') {
    watchTheme();
}

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
