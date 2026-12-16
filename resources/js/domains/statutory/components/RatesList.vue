<script setup lang="ts">
import { PercentIcon } from '@lucide/vue';

import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDate } from '@/shared/lib/format';
import { kindLabels, unverifiedNote } from '../schemas/labels';
import type { RateGroup } from '../types';

defineProps<{ groups: RateGroup[] }>();
</script>

<template>
    <Card data-tour="daftar-tarif">
        <CardHeader>
            <h2 class="text-base font-medium">Tarif yang tersimpan</h2>
            <CardDescription>
                Tiap baris berlaku sejak tanggalnya. Perhitungan memakai yang terbaru yang sudah berlaku. Periode yang
                sudah dikunci tidak berubah walau tarif diganti.
            </CardDescription>
        </CardHeader>
        <CardContent>
            <Empty v-if="!groups.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><PercentIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada tarif</EmptyTitle>
                    <EmptyDescription>
                        Muat tarif bawaan, atau tambah satu per satu dengan peraturan sumbernya.
                    </EmptyDescription>
                </EmptyHeader>
            </Empty>
            <Table v-else>
                <TableHeader>
                    <TableRow>
                        <TableHead>Tarif</TableHead>
                        <TableHead>Berlaku sejak</TableHead>
                        <TableHead>Nilai</TableHead>
                        <TableHead>Sumber</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="group in groups" :key="`${group.kind}-${group.code}-${group.effective_from}`">
                        <TableCell>
                            {{ kindLabels[group.kind] }}
                            <span v-if="group.code !== '-'" class="block text-xs text-muted-foreground">
                                {{ group.code }}
                            </span>
                        </TableCell>
                        <TableCell>
                            {{ formatDate(group.effective_from) }}
                            <Badge v-if="group.in_force" variant="secondary" class="ml-1">Dipakai</Badge>
                        </TableCell>
                        <TableCell class="tabular-nums">{{ group.value }}</TableCell>
                        <TableCell class="max-w-md whitespace-normal">
                            {{ group.source }}
                            <span v-if="group.note" class="block text-xs text-muted-foreground">{{ group.note }}</span>
                            <Badge v-if="!group.verified" variant="destructive" class="mt-1">
                                {{ unverifiedNote }}
                            </Badge>
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </CardContent>
    </Card>
</template>
