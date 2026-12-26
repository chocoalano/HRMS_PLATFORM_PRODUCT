<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { GitBranchIcon } from '@lucide/vue';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDateTime } from '@/shared/lib/format';
import { analyticsRoutes } from '../api/routes';
import { rowActions } from '../schemas/audit';
import { categoryLabels, categoryTones, correctionKindLabels, metaLabels } from '../schemas/labels';
import type { AuditCan, TrailEntry } from '../types';

/**
 * The rows of the trail. A row is shown as the server let it through and is never changed: a note beside
 * it is the only thing that can be added, and only by whoever keeps the trail.
 */
defineProps<{ entries: TrailEntry[]; can: AuditCan }>();

const emit = defineEmits<{
    correct: [entry: TrailEntry];
    hold: [kind: 'object' | 'actor', entry: TrailEntry];
}>();

/** A value of `meta` as a line of text: a list is joined, the rest is said as it is. */
function said(value: unknown): string {
    if (Array.isArray(value)) {
        return value.map(String).join(', ');
    }

    return typeof value === 'boolean' ? (value ? 'ya' : 'tidak') : String(value);
}

const hasMeta = (entry: TrailEntry) => entry.meta !== null && Object.keys(entry.meta).length > 0;
</script>

<template>
    <Table>
        <TableHeader>
            <TableRow>
                <TableHead>Waktu</TableHead>
                <TableHead>Peristiwa</TableHead>
                <TableHead>Pelaku</TableHead>
                <TableHead>Objek</TableHead>
                <TableHead>Rincian</TableHead>
                <TableHead v-if="can.manage"><span class="sr-only">Tindakan</span></TableHead>
            </TableRow>
        </TableHeader>
        <TableBody>
            <TableRow v-for="entry in entries" :key="entry.id">
                <TableCell class="whitespace-nowrap align-top">{{ formatDateTime(entry.at) }}</TableCell>
                <TableCell class="align-top">
                    <span class="font-medium">{{ entry.label ?? entry.action }}</span>
                    <span class="block font-mono text-xs text-muted-foreground">{{ entry.action }}</span>
                    <span class="mt-1 flex flex-wrap gap-1">
                        <Badge v-if="entry.category" :variant="categoryTones[entry.category]">{{
                            categoryLabels[entry.category]
                        }}</Badge>
                        <Badge v-if="entry.sensitive" variant="destructive">Sensitif</Badge>
                    </span>
                </TableCell>
                <TableCell class="align-top">
                    <Link
                        v-if="entry.actor"
                        :href="`${analyticsRoutes.trail}?actor=${encodeURIComponent(entry.actor.sub)}`"
                        class="underline-offset-4 hover:underline"
                    >
                        {{ entry.actor.name ?? 'Akun yang sudah dihapus' }}
                    </Link>
                    <span v-else class="text-muted-foreground">Sistem</span>
                </TableCell>
                <TableCell class="align-top">
                    <template v-if="entry.subject">
                        {{ entry.subject.text }}
                        <span v-if="entry.subject.name" class="block text-xs text-muted-foreground">{{
                            entry.subject.name
                        }}</span>
                    </template>
                    <span v-else class="text-muted-foreground">-</span>
                </TableCell>
                <TableCell class="max-w-80 align-top">
                    <dl v-if="hasMeta(entry)" class="flex flex-col gap-0.5 text-sm">
                        <div v-for="(value, key) in entry.meta" :key="key" class="flex gap-1">
                            <dt class="text-muted-foreground">{{ metaLabels[key] ?? key }}:</dt>
                            <dd class="min-w-0 break-words">{{ said(value) }}</dd>
                        </div>
                    </dl>
                    <p v-else-if="entry.meta === null" class="text-sm text-muted-foreground">
                        Isi rinci disembunyikan: aksi ini tidak punya daftar kunci yang boleh ditampilkan.
                    </p>
                    <p v-if="entry.purpose" class="mt-1 text-sm">Keperluan: {{ entry.purpose }}</p>
                    <p v-if="entry.before || entry.after" class="mt-1 font-mono text-xs text-muted-foreground">
                        Sidik {{ entry.before ?? '-' }} → {{ entry.after ?? '-' }}
                    </p>
                    <Link
                        v-if="entry.correlation_id"
                        :href="analyticsRoutes.chain(entry.correlation_id)"
                        class="mt-1 inline-flex items-center gap-1 text-xs text-muted-foreground underline-offset-4 hover:underline"
                    >
                        <GitBranchIcon aria-hidden="true" class="size-3" />
                        Lihat rantai
                    </Link>
                    <section
                        v-if="entry.corrections.length"
                        class="mt-2 flex flex-col gap-1 rounded-md border bg-muted/40 p-2 text-sm"
                    >
                        <h3 class="text-xs font-medium">Catatan koreksi</h3>
                        <p v-for="note in entry.corrections" :key="note.id">
                            <Badge variant="outline">{{ correctionKindLabels[note.kind] }}</Badge>
                            {{ note.reason }}
                            <span class="block text-xs text-muted-foreground">
                                {{ note.by }}, {{ formatDateTime(note.at) }}
                            </span>
                        </p>
                    </section>
                </TableCell>
                <TableCell v-if="can.manage" class="align-top">
                    <span class="flex flex-wrap justify-end gap-1">
                        <Button
                            v-if="rowActions(entry, can).includes('correct')"
                            size="sm"
                            variant="outline"
                            @click="emit('correct', entry)"
                            >Koreksi</Button
                        >
                        <Button
                            v-if="rowActions(entry, can).includes('hold_object')"
                            size="sm"
                            variant="ghost"
                            @click="emit('hold', 'object', entry)"
                            >Tahan objek</Button
                        >
                        <Button
                            v-if="rowActions(entry, can).includes('hold_actor')"
                            size="sm"
                            variant="ghost"
                            @click="emit('hold', 'actor', entry)"
                            >Tahan pelaku</Button
                        >
                    </span>
                </TableCell>
            </TableRow>
        </TableBody>
    </Table>
</template>
