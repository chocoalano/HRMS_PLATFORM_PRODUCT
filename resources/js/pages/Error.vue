<script setup lang="ts">
import { Head, Link, usePage } from '@inertiajs/vue3';
import { computed } from 'vue';

import { Button } from '@/components/ui/button';
import type { PageProps } from '@/types';

const props = defineProps<{
    error: {
        status: number;
        message: string;
    };
}>();

const explanations: Record<number, [string, string]> = {
    401: ['Sesi Anda telah berakhir', 'Silakan masuk kembali untuk melanjutkan.'],
    403: ['Anda tidak punya akses', 'Halaman ini memerlukan izin yang belum Anda miliki di organisasi ini.'],
    404: ['Halaman tidak ditemukan', 'Alamatnya salah, atau data yang Anda cari sudah tidak ada.'],
    409: ['Organisasi aktif sudah berganti', 'Halaman ini dibuka untuk organisasi lain. Muat ulang, lalu coba lagi.'],
    419: ['Halaman kedaluwarsa', 'Muat ulang halaman, lalu coba lagi.'],
    422: ['Data tidak dapat diproses', 'Periksa kembali isian Anda, lalu coba lagi.'],
    429: ['Terlalu banyak permintaan', 'Tunggu sebentar sebelum mencoba lagi.'],
    500: ['Terjadi kesalahan di sistem', 'Coba lagi sebentar lagi. Jika tetap gagal, hubungi administrator.'],
    503: ['Layanan sedang tidak tersedia', 'Coba lagi sebentar lagi.'],
};

const page = usePage();
// Shared props that failed to resolve are left out of an error page.
const shared = computed(() => page.props as Partial<PageProps>);
const explanation = computed(
    () => explanations[props.error.status] ?? ['Terjadi kesalahan', 'Coba lagi sebentar lagi.'],
);
const standalone = computed(() => !shared.value.auth?.tenant);
const home = computed(() => (shared.value.auth?.user ? '/dashboard' : '/'));
const title = computed(() =>
    shared.value.appName ? `${explanation.value[0]} · ${shared.value.appName}` : explanation.value[0],
);
</script>

<template>
    <Head :title="title" />

    <!-- Inside the app shell, which holds the page's `main`, while an organisation is active. -->
    <component
        :is="standalone ? 'main' : 'section'"
        class="flex flex-col items-center justify-center gap-4 px-6 py-16 text-center"
        :class="{ 'min-h-svh bg-muted/40': standalone }"
    >
        <p class="text-5xl font-semibold tracking-tight text-muted-foreground">{{ error.status }}</p>
        <div class="flex max-w-md flex-col gap-1">
            <h1 class="text-xl font-semibold">{{ explanation[0] }}</h1>
            <p class="text-muted-foreground">{{ explanation[1] }}</p>
        </div>
        <Button as-child variant="outline">
            <Link :href="home">{{ home === '/' ? 'Ke halaman depan' : 'Kembali ke Dashboard' }}</Link>
        </Button>
    </component>
</template>
