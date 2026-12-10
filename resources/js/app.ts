import '../css/app.css';
import type { PageProps } from '@/types';
import { createInertiaApp, router } from '@inertiajs/vue3';
import { resolvePageComponent } from 'laravel-vite-plugin/inertia-helpers';
import type { DefineComponent } from 'vue';

import AppLayout from '@/layouts/AppLayout.vue';

void createInertiaApp({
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

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
