<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { EyeIcon, RotateCwIcon, Trash2Icon } from '@lucide/vue';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDateTime } from '@/shared/lib/format';
import { integrationsRoutes } from '../api/routes';
import { sourceLabels } from '../schemas/labels';
import type { DeadLetter } from '../types';

/**
 * What waits in the queue of what failed: where each item came from and why it is there. Nothing of what
 * was sent is here, not even masked; the queue knows the event, its number, where it was going, and the
 * sentence the failure left.
 */
const props = withDefaults(defineProps<{ letters: DeadLetter[]; selected: number[]; selectable?: boolean }>(), {
    selectable: true,
});

const emit = defineEmits<{
    resend: [letter: DeadLetter];
    discard: [letter: DeadLetter];
    resendSelected: [];
    'update:selected': [ids: number[]];
}>();

const allPicked = () => props.letters.length > 0 && props.letters.every((letter) => props.selected.includes(letter.id));

function pick(id: number, on: boolean) {
    const rest = props.selected.filter((one) => one !== id);
    emit('update:selected', on ? [...rest, id] : rest);
}
</script>

<template>
    <Table>
        <TableHeader>
            <TableRow>
                <TableHead v-if="selectable" class="w-10">
                    <Checkbox
                        aria-label="Pilih semua"
                        :model-value="allPicked()"
                        @update:model-value="
                            emit('update:selected', $event === true ? letters.map((letter) => letter.id) : [])
                        "
                    />
                </TableHead>
                <TableHead>Sumber</TableHead>
                <TableHead>Event</TableHead>
                <TableHead>Alasan gagal</TableHead>
                <TableHead class="text-right">Percobaan</TableHead>
                <TableHead><span class="sr-only">Tindakan</span></TableHead>
            </TableRow>
        </TableHeader>
        <TableBody>
            <TableRow v-for="letter in letters" :key="`${letter.source}-${letter.id}`">
                <TableCell v-if="selectable">
                    <Checkbox
                        :aria-label="`Pilih butir ${letter.id}`"
                        :model-value="selected.includes(letter.id)"
                        @update:model-value="pick(letter.id, $event === true)"
                    />
                </TableCell>
                <TableCell>
                    <Badge variant="outline">{{ sourceLabels[letter.source] }}</Badge>
                    <span v-if="letter.target" class="block pt-1 text-xs text-muted-foreground">{{
                        letter.target
                    }}</span>
                </TableCell>
                <TableCell>
                    <span class="font-medium break-all">{{ letter.event }}</span>
                    <span class="block text-xs break-all text-muted-foreground">{{ letter.reference }}</span>
                    <span class="block text-xs text-muted-foreground">{{ formatDateTime(letter.failed_at) }}</span>
                </TableCell>
                <TableCell class="max-w-xs text-sm break-words whitespace-normal">
                    <template v-if="letter.error">{{ letter.error }}</template>
                    <span v-else class="text-muted-foreground">Alasan tidak tercatat</span>
                </TableCell>
                <TableCell class="text-right tabular-nums">{{ letter.attempts }} percobaan</TableCell>
                <TableCell class="text-right">
                    <div class="flex justify-end gap-2">
                        <Button size="sm" variant="ghost" as-child>
                            <Link :href="integrationsRoutes.deadLetter(letter.source, letter.id)">
                                <EyeIcon aria-hidden="true" />
                                Lihat isi
                            </Link>
                        </Button>
                        <Button size="sm" variant="outline" @click="emit('resend', letter)">
                            <RotateCwIcon aria-hidden="true" />
                            Kirim ulang
                        </Button>
                        <Button size="sm" variant="ghost" @click="emit('discard', letter)">
                            <Trash2Icon aria-hidden="true" />
                            Buang
                        </Button>
                    </div>
                </TableCell>
            </TableRow>
        </TableBody>
    </Table>
    <div v-if="selectable && selected.length" class="mt-4 flex flex-wrap items-center gap-3 text-sm">
        <span>{{ selected.length }} dipilih</span>
        <Button size="sm" variant="outline" @click="emit('resendSelected')">
            <RotateCwIcon aria-hidden="true" />
            Kirim ulang yang dipilih
        </Button>
    </div>
</template>
