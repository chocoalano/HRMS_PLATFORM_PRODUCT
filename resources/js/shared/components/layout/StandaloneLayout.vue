<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { FileSpreadsheetIcon, HistoryIcon, ShieldCheckIcon, UsersIcon } from '@lucide/vue';

import AppTile from '@/shared/components/layout/AppTile.vue';
import ThemeToggle from '@/shared/components/layout/ThemeToggle.vue';

/** The two columns of the platform's sign-in pages, for the pages that come before the sidebar. */
defineProps<{ title: string; subtitle?: string }>();

const page = usePage();

const assurances = [
    [UsersIcon, 'Satu data karyawan', 'Identitas, jabatan, dan status tiap orang di satu tempat.'],
    [FileSpreadsheetIcon, 'Impor dan ekspor', 'Masukkan banyak karyawan sekaligus, unduh kapan saja.'],
    [ShieldCheckIcon, 'Akses sesuai peran', 'Tiap orang hanya melihat dan mengubah yang diizinkan.'],
    [HistoryIcon, 'Setiap perubahan tercatat', 'Jejak audit menyimpan siapa mengubah apa.'],
] as const;
</script>

<template>
    <div class="relative grid min-h-svh lg:grid-cols-[minmax(0,5fr)_minmax(0,6fr)]">
        <ThemeToggle class="absolute top-3 right-3" />

        <aside class="hidden flex-col justify-between border-r bg-muted p-12 lg:flex dark:bg-card">
            <span class="inline-flex items-center gap-2 text-xl font-semibold tracking-tight">
                <AppTile />
                {{ page.props.appName }}
            </span>

            <div class="max-w-md">
                <p class="text-4xl leading-tight font-semibold tracking-tight">Kelola karyawan seluruh organisasi</p>
                <ul class="mt-10 space-y-6">
                    <li v-for="[icon, heading, body] in assurances" :key="heading" class="flex gap-4">
                        <span class="flex size-10 shrink-0 items-center justify-center rounded-lg border bg-background">
                            <component :is="icon" aria-hidden="true" class="size-5" />
                        </span>
                        <span>
                            <span class="block font-medium">{{ heading }}</span>
                            <span class="block text-sm text-muted-foreground">{{ body }}</span>
                        </span>
                    </li>
                </ul>
            </div>

            <p class="text-sm text-muted-foreground">{{ page.props.appName }} · masuk lewat SSO perusahaan</p>
        </aside>

        <div class="flex min-w-0 flex-col items-center justify-center px-4 py-10 sm:px-8">
            <main class="w-full max-w-sm">
                <span class="mb-8 inline-flex items-center gap-2 text-xl font-semibold tracking-tight lg:hidden">
                    <AppTile />
                    {{ page.props.appName }}
                </span>
                <h1 class="text-2xl font-semibold tracking-tight">{{ title }}</h1>
                <p v-if="subtitle" class="mt-1.5 text-sm break-words text-muted-foreground">{{ subtitle }}</p>
                <div class="mt-7">
                    <slot />
                </div>
            </main>

            <div v-if="$slots.footer" class="mt-8">
                <slot name="footer" />
            </div>
        </div>
    </div>
</template>
