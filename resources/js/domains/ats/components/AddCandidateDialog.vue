<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { computed, ref, watch } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { Input } from '@/shared/components/ui/input';
import { Spinner } from '@/shared/components/ui/spinner';
import { candidateRoutes } from '../api/candidates';
import { useApply } from '../composables/usePipeline';
import type { Choice } from '../types/pipeline';

const props = defineProps<{ tenant: string; requisition: number; choices: Choice[] }>();
const open = defineModel<boolean>('open', { default: false });

const { form, refusal, apply } = useApply(props.tenant);
const search = ref('');
const shown = computed(() => {
    const word = search.value.trim().toLowerCase();

    return props.choices.filter((one) => one.name.toLowerCase().includes(word));
});

watch(open, (now) => {
    if (!now) return;
    search.value = '';
    form.clearErrors();
});
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Masukkan kandidat</DialogTitle>
                <DialogDescription>
                    Yang tampil hanya kandidat dengan persetujuan berlaku yang belum berproses di lowongan ini.
                </DialogDescription>
            </DialogHeader>
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <template v-if="choices.length">
                <Input v-model="search" type="search" aria-label="Cari nama kandidat" placeholder="Cari nama" />
                <ul class="max-h-72 divide-y overflow-y-auto rounded-lg border">
                    <li v-for="one in shown" :key="one.id" class="flex items-center justify-between gap-3 px-3 py-2">
                        <span class="min-w-0 text-sm break-words">{{ one.name }}</span>
                        <Button
                            size="sm"
                            variant="outline"
                            :aria-label="`Masukkan ${one.name}`"
                            :disabled="form.processing"
                            :aria-busy="form.processing && form.candidate_id === one.id"
                            @click="apply(requisition, one.id)"
                        >
                            <Spinner v-if="form.processing && form.candidate_id === one.id" />
                            Masukkan
                        </Button>
                    </li>
                    <li v-if="!shown.length" class="px-3 py-2 text-sm text-muted-foreground">Tidak ada yang cocok.</li>
                </ul>
            </template>
            <p v-else class="text-sm text-muted-foreground">Tidak ada kandidat yang bisa dimasukkan saat ini.</p>
            <DialogFooter>
                <Button as-child variant="ghost">
                    <Link :href="candidateRoutes.page">Buka daftar kandidat</Link>
                </Button>
                <Button variant="outline" @click="open = false">Selesai</Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>
</template>
