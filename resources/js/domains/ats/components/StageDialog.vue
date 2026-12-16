<script setup lang="ts">
import { ArrowDownIcon, ArrowUpIcon, PencilIcon, PlusIcon, Trash2Icon } from '@lucide/vue';
import { computed, ref, watch } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Badge } from '@/shared/components/ui/badge';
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
import { useStages } from '../composables/usePipeline';
import { reordered } from '../schemas/pipeline';
import type { Stage } from '../types/pipeline';

const props = defineProps<{ tenant: string; requisition: number; stages: Stage[] }>();
const open = defineModel<boolean>('open', { default: false });

const { form, rename, change, renaming, refusal, add, edit, save, order, remove } = useStages(
    props.tenant,
    () => props.requisition,
);
/** The stage waiting for a yes before it is removed. */
const removing = ref<number | null>(null);
const busy = computed(() => change.processing || rename.processing || form.processing);

watch(open, (now) => {
    if (!now) return;
    renaming.value = null;
    removing.value = null;
    form.name = '';
    form.clearErrors();
    change.clearErrors();
});
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Atur tahap</DialogTitle>
                <DialogDescription>
                    Hanya untuk lowongan ini. Tahap yang berisi kandidat tidak bisa dihapus.
                </DialogDescription>
            </DialogHeader>
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <ol class="divide-y">
                <li v-for="stage in stages" :key="stage.id" class="flex flex-col gap-2 py-2">
                    <form v-if="renaming === stage.id" novalidate class="flex flex-col gap-2" @submit.prevent="save">
                        <div class="flex gap-2">
                            <Input
                                v-model="rename.name"
                                maxlength="60"
                                :aria-label="`Nama baru untuk ${stage.name}`"
                                :aria-invalid="rename.errors.name ? true : undefined"
                                :aria-describedby="rename.errors.name ? 'pl-rename-error' : undefined"
                            />
                            <Button type="submit" size="sm" :disabled="busy">Simpan</Button>
                            <Button type="button" size="sm" variant="ghost" @click="renaming = null">Batal</Button>
                        </div>
                        <p v-if="rename.errors.name" id="pl-rename-error" class="text-sm text-destructive">
                            {{ rename.errors.name }}
                        </p>
                    </form>
                    <div v-else-if="removing === stage.id" class="flex flex-wrap items-center justify-between gap-2">
                        <span class="text-sm">Hapus tahap {{ stage.name }}?</span>
                        <span class="flex gap-1">
                            <Button
                                size="sm"
                                variant="destructive"
                                :disabled="busy"
                                @click="
                                    remove(stage.id);
                                    removing = null;
                                "
                            >
                                Hapus
                            </Button>
                            <Button size="sm" variant="ghost" @click="removing = null">Batal</Button>
                        </span>
                    </div>
                    <div v-else class="flex items-center justify-between gap-2">
                        <span class="flex min-w-0 items-center gap-2 text-sm">
                            <span class="min-w-0 break-words">{{ stage.name }}</span>
                            <Badge v-if="stage.kind !== 'active'" variant="outline">Tetap di akhir</Badge>
                        </span>
                        <span class="flex shrink-0">
                            <template v-if="stage.kind === 'active'">
                                <Button
                                    variant="ghost"
                                    size="icon-sm"
                                    :aria-label="`Naikkan ${stage.name}`"
                                    :disabled="busy || !reordered(stages, stage.id, -1)"
                                    @click="order(reordered(stages, stage.id, -1))"
                                >
                                    <ArrowUpIcon aria-hidden="true" />
                                </Button>
                                <Button
                                    variant="ghost"
                                    size="icon-sm"
                                    :aria-label="`Turunkan ${stage.name}`"
                                    :disabled="busy || !reordered(stages, stage.id, 1)"
                                    @click="order(reordered(stages, stage.id, 1))"
                                >
                                    <ArrowDownIcon aria-hidden="true" />
                                </Button>
                            </template>
                            <Button
                                variant="ghost"
                                size="icon-sm"
                                :aria-label="`Ganti nama ${stage.name}`"
                                @click="edit(stage)"
                            >
                                <PencilIcon aria-hidden="true" />
                            </Button>
                            <Button
                                v-if="stage.kind === 'active'"
                                variant="ghost"
                                size="icon-sm"
                                :aria-label="`Hapus ${stage.name}`"
                                @click="removing = stage.id"
                            >
                                <Trash2Icon aria-hidden="true" />
                            </Button>
                        </span>
                    </div>
                </li>
            </ol>
            <form novalidate class="flex flex-col gap-2" @submit.prevent="add">
                <div class="flex gap-2">
                    <Input
                        v-model="form.name"
                        maxlength="60"
                        aria-label="Nama tahap baru"
                        placeholder="Nama tahap baru"
                        :aria-invalid="form.errors.name ? true : undefined"
                        :aria-describedby="form.errors.name ? 'pl-stage-error' : undefined"
                    />
                    <Button type="submit" variant="outline" :disabled="busy" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        <PlusIcon v-else aria-hidden="true" />
                        Tambah
                    </Button>
                </div>
                <p v-if="form.errors.name" id="pl-stage-error" class="text-sm text-destructive">
                    {{ form.errors.name }}
                </p>
            </form>
            <DialogFooter>
                <Button variant="outline" @click="open = false">Selesai</Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>
</template>
