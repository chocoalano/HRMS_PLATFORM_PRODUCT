<script setup lang="ts">
import { ref } from 'vue';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { formatDateTime, formatNumber } from '@/shared/lib/format';
import type { ImportRun } from '../types';

defineProps<{ runs: ImportRun[] }>();

/** The import whose problems are shown. */
const open = ref<number | null>(null);
</script>

<template>
    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">Riwayat impor</h2>
            <CardDescription>Dua puluh impor terakhir: siapa, kapan, hasilnya, dan apa yang salah.</CardDescription>
        </CardHeader>
        <CardContent>
            <p v-if="!runs.length" class="text-sm text-muted-foreground">Belum ada file yang diimpor.</p>
            <ol v-else class="flex flex-col divide-y">
                <li v-for="run in runs" :key="run.id" class="flex flex-col gap-1 py-3 first:pt-0">
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <p class="text-sm font-medium break-all">{{ run.file_name }}</p>
                        <Badge :variant="run.outcome === 'imported' ? 'default' : 'destructive'">
                            {{ run.outcome === 'imported' ? 'Berhasil' : 'Ditolak' }}
                        </Badge>
                    </div>
                    <p class="text-sm text-muted-foreground">
                        {{ run.actor ?? 'Tidak diketahui' }} · {{ formatDateTime(run.created_at) }}
                    </p>
                    <p v-if="run.outcome === 'imported'" class="text-sm">
                        {{ formatNumber(run.created) }} ditambahkan, {{ formatNumber(run.updated) }} diperbarui.
                    </p>
                    <template v-else>
                        <p class="text-sm">
                            {{ formatNumber(run.error_count) }} masalah, tidak ada data yang disimpan.
                        </p>
                        <Button
                            variant="ghost"
                            size="sm"
                            class="self-start"
                            :aria-expanded="open === run.id"
                            @click="open = open === run.id ? null : run.id"
                        >
                            {{ open === run.id ? 'Sembunyikan masalah' : 'Lihat masalah' }}
                        </Button>
                        <ul v-if="open === run.id" class="flex flex-col gap-1 text-sm text-muted-foreground">
                            <li v-for="(problem, index) in run.errors" :key="index">
                                {{ problem.row > 0 ? `Baris ${problem.row}` : 'Seluruh file' }}: {{ problem.message }}
                            </li>
                            <li v-if="run.error_count > run.errors.length">
                                Dan {{ formatNumber(run.error_count - run.errors.length) }} masalah lain.
                            </li>
                        </ul>
                    </template>
                </li>
            </ol>
        </CardContent>
    </Card>
</template>
