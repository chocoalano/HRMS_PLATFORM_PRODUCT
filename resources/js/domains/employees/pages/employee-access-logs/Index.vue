<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { ChevronLeftIcon, ChevronRightIcon, EyeIcon } from '@lucide/vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import {
    Table,
    TableBody,
    TableCaption,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from '@/shared/components/ui/table';
import { formatDateTime, formatNumber } from '@/shared/lib/format';
import { relativeUrl } from '@/shared/lib/utils';
import { accessActionLabels } from '../../schemas/labels';
import type { AccessLogEntry, Paged } from '../../types';

defineProps<{ tenant: string; entries: Paged<AccessLogEntry> }>();

const guide = {
    id: 'akses-data',
    tour: [
        { target: 'kosong', title: 'Belum ada catatan', text: 'Setiap akses ke data rahasia akan tercatat di sini.' },
        {
            target: 'daftar',
            title: 'Jejak akses',
            text: 'Siapa membuka, mengubah, atau mengunduh data rahasia. Catatan ini tidak bisa dihapus.',
        },
    ],
    steps: [
        'Daftar ini mencatat setiap kali data rahasia dibuka, diubah, diunduh, atau diekspor. Yang terbaru di atas.',
        'Kolom Data menunjukkan nomor karyawan, bulan payroll, pengajuan cuti, atau nomor kandidat yang bersangkutan; "employees" berarti banyak karyawan sekaligus.',
        'Catatan ini tidak bisa diubah atau dihapus. Laporkan akses yang tidak dikenal kepada atasan HR.',
    ],
};

/** "XLSX, 120 baris" for an export; nothing for the rest. */
function detail({ meta }: AccessLogEntry) {
    const rows = meta.count ?? meta.rows;

    return [meta.format?.toUpperCase(), rows === undefined ? null : `${formatNumber(rows)} baris`]
        .filter(Boolean)
        .join(', ');
}

/** Payroll months, leave requests and candidates in words; an employee number stays as it is. */
function data({ subject }: AccessLogEntry) {
    if (!subject) return '—';

    return subject
        .replace(/^payroll:/, 'Payroll ')
        .replace(/^leave_request:/, 'Pengajuan cuti #')
        .replace(/^ats_candidate:/, 'Kandidat #');
}
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Akses data rahasia"
        description="Siapa membuka, mengunduh, dan mengekspor data karyawan yang dirahasiakan."
    />

    <Empty data-tour="kosong" v-if="!entries.data.length">
        <EmptyHeader>
            <EmptyMedia variant="icon"><EyeIcon /></EmptyMedia>
            <EmptyTitle>Belum ada akses tercatat</EmptyTitle>
            <EmptyDescription>Catatan muncul begitu seseorang membuka atau mengekspor data rahasia.</EmptyDescription>
        </EmptyHeader>
    </Empty>

    <template v-else>
        <Card data-tour="daftar" class="gap-0 py-0">
            <Table>
                <TableCaption class="sr-only">Akses ke data rahasia, yang terbaru di atas</TableCaption>
                <TableHeader class="bg-muted">
                    <TableRow class="hover:bg-transparent">
                        <TableHead scope="col" class="pl-4">Waktu</TableHead>
                        <TableHead scope="col">Siapa</TableHead>
                        <TableHead scope="col">Tindakan</TableHead>
                        <TableHead scope="col" class="pr-4">Data</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="entry in entries.data" :key="entry.id">
                        <TableCell class="pl-4 tabular-nums">{{ formatDateTime(entry.created_at) }}</TableCell>
                        <TableCell>{{ entry.actor ?? 'Sistem' }}</TableCell>
                        <TableCell class="whitespace-normal">
                            {{ accessActionLabels[entry.action] ?? entry.action }}
                            <span v-if="detail(entry)" class="block text-xs text-muted-foreground">
                                {{ detail(entry) }}
                            </span>
                        </TableCell>
                        <TableCell class="pr-4">{{ data(entry) }}</TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </Card>

        <footer class="mt-4 flex flex-wrap items-center justify-between gap-3 px-1">
            <p class="text-sm text-muted-foreground">
                Menampilkan {{ formatNumber(entries.from ?? 0) }}–{{ formatNumber(entries.to ?? 0) }} dari
                {{ formatNumber(entries.total) }} catatan
            </p>
            <nav v-if="entries.prev_page_url || entries.next_page_url" class="flex gap-1" aria-label="Halaman catatan">
                <Button v-if="entries.prev_page_url" as-child size="sm" variant="ghost">
                    <Link :href="relativeUrl(entries.prev_page_url)">
                        <ChevronLeftIcon aria-hidden="true" />
                        Sebelumnya
                    </Link>
                </Button>
                <Button v-if="entries.next_page_url" as-child size="sm" variant="ghost">
                    <Link :href="relativeUrl(entries.next_page_url)">
                        Berikutnya
                        <ChevronRightIcon aria-hidden="true" />
                    </Link>
                </Button>
            </nav>
        </footer>
    </template>
</template>
