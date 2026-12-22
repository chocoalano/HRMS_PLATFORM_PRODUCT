<script setup lang="ts">
import { PencilIcon, PlusIcon, Trash2Icon } from '@lucide/vue';
import { computed } from 'vue';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { useCycleCompetencies, type ChoiceDraft } from '../composables/useCycles';
import { options, targetLabels } from '../schemas/performance';
import type { CycleCompetency } from '../types/performance';

const props = defineProps<{
    tenant: string;
    cycle: number;
    held: CycleCompetency[];
    library: { id: number; name: string }[];
    departments: string[];
    positions: string[];
    editable: boolean;
}>();

const chooser = useCycleCompetencies(
    props.tenant,
    () => props.cycle,
    () => props.held,
);
const { form, editing, error } = chooser;

const targets = options(targetLabels);
/** What the cycle holds stays choosable after it left the library. */
const competencyOptions = computed(() => {
    const known = new Map(props.library.map((one) => [one.id, one.name]));
    for (const one of props.held) if (!known.has(one.competency_id)) known.set(one.competency_id, one.name);

    return [...known].map(([value, label]) => ({ value: String(value), label }));
});
const named = (choice: ChoiceDraft) =>
    (choice.target === 'department' ? props.departments : props.positions).map((name) => ({
        value: name,
        label: name,
    }));
</script>

<template>
    <Card>
        <CardHeader class="flex flex-row flex-wrap items-center justify-between gap-2">
            <h2 class="text-base font-medium">Kompetensi yang dinilai</h2>
            <Button v-if="editable" variant="outline" size="sm" @click="chooser.open">
                <PencilIcon aria-hidden="true" />
                Atur
            </Button>
        </CardHeader>
        <CardContent>
            <p v-if="!held.length" class="text-sm text-muted-foreground" role="status">
                Belum ada kompetensi. Pilih dari pustaka kompetensi.
            </p>
            <ul v-else class="divide-y text-sm">
                <li v-for="(one, at) in held" :key="at" class="flex flex-wrap items-center gap-2 py-2">
                    <span class="font-medium break-words">{{ one.name }}</span>
                    <Badge variant="outline">
                        {{ one.target === 'all' ? targetLabels.all : one.target_name }}
                    </Badge>
                </li>
            </ul>
        </CardContent>
    </Card>

    <Dialog v-model:open="editing">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
            <DialogHeader>
                <DialogTitle>Kompetensi siklus ini</DialogTitle>
                <DialogDescription>
                    Daftar untuk jabatan dipakai lebih dulu, lalu departemen, lalu yang berlaku untuk semua.
                </DialogDescription>
            </DialogHeader>
            <form novalidate class="flex min-w-0 flex-col gap-4" @submit.prevent="chooser.save">
                <ol class="flex flex-col gap-3">
                    <li v-for="(choice, at) in form.items" :key="at" class="flex flex-col gap-2 rounded-lg border p-3">
                        <div class="flex items-center gap-2">
                            <OptionSelect
                                v-model="choice.competency_id"
                                class="w-full"
                                :options="competencyOptions"
                                :aria-label="`Kompetensi baris ${at + 1}`"
                            />
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon-sm"
                                :aria-label="`Hapus baris ${at + 1}`"
                                @click="chooser.drop(at)"
                            >
                                <Trash2Icon aria-hidden="true" />
                            </Button>
                        </div>
                        <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
                            <OptionSelect
                                :model-value="choice.target"
                                class="w-full"
                                :options="targets"
                                :aria-label="`Berlaku untuk, baris ${at + 1}`"
                                @update:model-value="
                                    (value) => {
                                        choice.target = value as typeof choice.target;
                                        choice.target_name = '';
                                    }
                                "
                            />
                            <OptionSelect
                                v-if="choice.target !== 'all'"
                                v-model="choice.target_name"
                                class="w-full"
                                :options="named(choice)"
                                :aria-label="`Nama departemen atau jabatan, baris ${at + 1}`"
                            />
                        </div>
                    </li>
                </ol>
                <p v-if="!competencyOptions.length" class="text-sm text-muted-foreground">
                    Pustaka kompetensi masih kosong.
                </p>
                <Button v-else type="button" variant="outline" size="sm" class="w-fit" @click="chooser.add">
                    <PlusIcon aria-hidden="true" />
                    Tambah kompetensi
                </Button>
                <p v-if="error" class="text-sm text-destructive" role="alert">{{ error }}</p>
                <DialogFooter>
                    <Button type="button" variant="ghost" @click="editing = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
