<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';
import { Spinner } from '@/shared/components/ui/spinner';

/**
 * A PDF shown on the page. The server sends lesson documents as downloads that may run nothing, so
 * the bytes are fetched and handed to the browser's viewer as a PDF, and only as a PDF.
 */
const props = defineProps<{ url: string; title: string }>();

const shown = ref<string | null>(null);
const loading = ref(false);
const failed = ref(false);

function close() {
    if (shown.value) URL.revokeObjectURL(shown.value);
    shown.value = null;
    failed.value = false;
}

async function show() {
    const asked = props.url;
    loading.value = true;
    failed.value = false;
    try {
        const response = await fetch(asked, { credentials: 'same-origin' });
        if (!response.ok) throw new Error(String(response.status));
        const contents = await response.arrayBuffer();
        if (asked === props.url) shown.value = URL.createObjectURL(new Blob([contents], { type: 'application/pdf' }));
    } catch {
        failed.value = true;
    } finally {
        loading.value = false;
    }
}

watch(() => props.url, close);
onBeforeUnmount(close);
</script>

<template>
    <div class="flex flex-col gap-3">
        <div class="flex flex-wrap gap-2">
            <Button v-if="!shown" :disabled="loading" :aria-busy="loading" @click="show">
                <Spinner v-if="loading" />
                Baca di sini
            </Button>
            <Button v-else variant="outline" @click="close">Tutup pratinjau</Button>
            <Button as="a" variant="outline" :href="url">Unduh PDF</Button>
        </div>
        <Notice v-if="failed" tone="danger">Berkas tidak bisa dibuka. Coba unduh.</Notice>
        <template v-if="shown">
            <iframe :src="shown" :title="title" class="h-[70dvh] w-full rounded-lg border" />
            <p class="text-sm text-muted-foreground">
                Bila halaman tidak tampil atau hanya sebagian di ponsel, unduh PDF-nya.
            </p>
        </template>
    </div>
</template>
