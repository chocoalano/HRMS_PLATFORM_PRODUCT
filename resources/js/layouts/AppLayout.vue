<script setup lang="ts">
import { Link, usePage } from '@inertiajs/vue3';
import {
    CircleCheckIcon,
    LayoutDashboardIcon,
    ShieldCheckIcon,
    UploadIcon,
    UserRoundIcon,
    UsersIcon,
    XIcon,
} from '@lucide/vue';
import { computed, onBeforeUnmount, ref, watch, type Component } from 'vue';

import SignOutButton from '@/components/SignOutButton.vue';
import TenantSwitcher from '@/components/TenantSwitcher.vue';
import { Button } from '@/components/ui/button';
import type { Permission } from '@/types';

type NavItem = {
    href: string;
    label: string;
    icon: Component;
    /** The address prefix that marks the item as the current page. */
    section: string;
    permission?: Permission;
};

const items: NavItem[] = [
    { href: '/dashboard', label: 'Dashboard', icon: LayoutDashboardIcon, section: '/dashboard' },
    { href: '/employees', label: 'Karyawan', icon: UsersIcon, section: '/employees', permission: 'employees.view' },
    {
        href: '/employee-imports/create',
        label: 'Impor',
        icon: UploadIcon,
        section: '/employee-imports',
        permission: 'employees.import',
    },
    { href: '/people', label: 'Izin', icon: ShieldCheckIcon, section: '/people', permission: 'permissions.manage' },
    { href: '/profile', label: 'Profil saya', icon: UserRoundIcon, section: '/profile', permission: 'self.view' },
];

const page = usePage();
const auth = computed(() => page.props.auth);
const visible = computed(() => items.filter((item) => !item.permission || auth.value.can[item.permission]));

function isCurrent(item: NavItem): boolean {
    const path = page.url.split(/[?#]/)[0];

    return path === item.section || path.startsWith(`${item.section}/`);
}

const toast = ref<string | null>(null);
let hideToast: ReturnType<typeof setTimeout> | undefined;

watch(
    () => page.flash,
    (flash) => {
        if (typeof flash.toast !== 'string') {
            return;
        }

        toast.value = flash.toast;
        clearTimeout(hideToast);
        hideToast = setTimeout(() => {
            toast.value = null;
        }, 6000);
    },
    { immediate: true },
);

onBeforeUnmount(() => clearTimeout(hideToast));
</script>

<template>
    <div class="flex min-h-svh flex-col bg-muted/40">
        <a
            href="#konten"
            class="sr-only rounded-md bg-background px-3 py-2 text-sm font-medium shadow focus:not-sr-only focus:absolute focus:top-2 focus:left-2 focus:z-50"
        >
            Lewati ke konten
        </a>

        <header class="border-b bg-background">
            <div class="mx-auto flex h-14 w-full max-w-6xl items-center gap-2 px-4">
                <Link href="/dashboard" class="shrink-0 rounded-sm font-semibold tracking-tight">
                    {{ page.props.appName }}
                </Link>
                <span aria-hidden="true" class="mx-1 h-5 w-px shrink-0 bg-border" />
                <div class="min-w-0">
                    <TenantSwitcher />
                </div>

                <div class="ml-auto flex shrink-0 items-center gap-3">
                    <div v-if="auth.user" class="hidden text-right text-sm leading-tight sm:block">
                        <p class="font-medium">{{ auth.user.name }}</p>
                        <p class="text-muted-foreground">{{ auth.user.email }}</p>
                    </div>
                    <SignOutButton />
                </div>
            </div>

            <nav aria-label="Navigasi utama" class="mx-auto w-full max-w-6xl px-4">
                <ul class="-mb-px flex gap-1 overflow-x-auto">
                    <li v-for="item in visible" :key="item.href">
                        <Link
                            :href="item.href"
                            :aria-current="isCurrent(item) ? 'page' : undefined"
                            class="inline-flex items-center gap-2 border-b-2 border-transparent px-3 py-2.5 text-sm whitespace-nowrap text-muted-foreground transition-colors outline-none hover:text-foreground focus-visible:rounded-sm focus-visible:ring-3 focus-visible:ring-ring/50 aria-[current=page]:border-primary aria-[current=page]:font-medium aria-[current=page]:text-foreground"
                        >
                            <component :is="item.icon" aria-hidden="true" class="size-4" />
                            {{ item.label }}
                        </Link>
                    </li>
                </ul>
            </nav>
        </header>

        <main id="konten" tabindex="-1" class="mx-auto w-full max-w-6xl flex-1 px-4 py-6 outline-none md:py-8">
            <slot />
        </main>

        <div role="status" aria-live="polite" class="pointer-events-none fixed right-4 bottom-4 z-50 flex max-w-sm">
            <div
                v-if="toast"
                class="pointer-events-auto flex items-start gap-3 rounded-lg border bg-background p-3 pl-4 text-sm shadow-lg"
            >
                <CircleCheckIcon aria-hidden="true" class="mt-0.5 size-4 shrink-0 text-primary" />
                <p class="flex-1">{{ toast }}</p>
                <Button variant="ghost" size="icon-xs" aria-label="Tutup pemberitahuan" @click="toast = null">
                    <XIcon aria-hidden="true" />
                </Button>
            </div>
        </div>
    </div>
</template>
