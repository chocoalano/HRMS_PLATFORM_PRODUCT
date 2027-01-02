<script setup lang="ts">
import { DownloadIcon, FileSpreadsheetIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { zonedParts } from '@/shared/lib/format';
import { payrollRoutes } from '../../api/routes';
import FilingGuide from '../../components/FilingGuide.vue';
import { chooseYear } from '../../composables/usePayroll';
import { rupiah, taxDisclaimer } from '../../schemas/labels';
import type { WithholdingRow } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { appName } = useAppName();

const props = defineProps<{
    tenant: string;
    year: number;
    periods: string[];
    rows: WithholdingRow[];
}>();

const guide = {
    id: 'payroll-withholding',
    tour: [
        {
            target: 'tahun',
            title: 'Tahun pajak',
            text: 'Angka diambil dari periode yang sudah dikunci pada tahun itu.',
        },
        {
            target: 'data-tahunan',
            title: 'Data per karyawan',
            text: 'Hanya karyawan yang masa pajaknya sudah diselesaikan yang punya angka. Sisanya menunggu periode terakhirnya dikunci.',
        },
        {
            target: 'unduh',
            title: 'Unduh',
            text: 'Dua CSV: data berurutan kolom templat BPA1 DJP, dan angka setahun dengan kolom seperti Formulir 1721-A1. Keduanya bukan dokumen DJP.',
        },
        {
            target: 'panduan-djp',
            title: 'Dari berkas ke DJP',
            text: 'Langkah ke e-Bupot dan Coretax, pemetaan kolom, apa yang tetap dikerjakan manusia, apa yang harus diperiksa ke DJP, dan sumbernya.',
        },
    ],
    steps: [
        'Kunci semua periode tahun itu, termasuk Desember atau bulan terakhir karyawan bekerja.',
        `Pilih tahun, periksa angkanya, lalu unduh CSV. Berkas BPA1 mengikuti urutan kolom templat DJP tertanggal 7 November 2024; kolom yang tidak bisa diketahui ${appName.value} dikosongkan dan dicatat di kolom terakhir tiap baris.`,
        'Data ini membantu mengisi bukti potong. Bukan bukti potong, bukan e-Bupot, dan bukan dokumen DJP.',
        `Baca panduan di bawah tabel: siapa yang masuk ke Coretax, apa yang diperiksa sebelum mengunggah, dan apa yang tetap dikerjakan manusia di DJP. ${appName.value} tidak terhubung ke DJP dan tidak menyimpan kredensialnya.`,
    ],
};

const years = computed(() => {
    const now = zonedParts(new Date()).year;
    const found = new Set([props.year]);
    for (let year = now - 5; year <= now + 1; year++) {
        found.add(year);
    }

    return [...found]
        .sort()
        .reverse()
        .map((year) => ({ value: String(year), label: String(year) }));
});
const settled = computed(() => props.rows.filter((row) => row.settled).length);
const money = (amount: number | null) => (amount === null ? '–' : rupiah(amount));
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Data bukti potong"
        description="PPh 21 setahun tiap karyawan, dalam kolom Formulir 1721-A1."
    />

    <div class="flex flex-col gap-6">
        <Notice tone="warning" title="Bukan dokumen DJP">
            {{ taxDisclaimer }} Data ini membantu mengisi bukti potong; penerbitan dan pelaporannya tetap lewat sistem
            DJP.
        </Notice>

        <Card>
            <CardHeader>
                <div class="flex flex-wrap items-end justify-between gap-3">
                    <div class="flex flex-col gap-2" data-tour="tahun">
                        <Label for="wh-year">Tahun pajak</Label>
                        <OptionSelect
                            id="wh-year"
                            :model-value="String(year)"
                            class="w-40"
                            :options="years"
                            @update:model-value="chooseYear(String($event))"
                        />
                    </div>
                    <div v-if="settled" class="flex flex-wrap gap-2" data-tour="unduh">
                        <Button as-child variant="outline">
                            <a :href="payrollRoutes.withholdingBpa1(year)" download>
                                <DownloadIcon aria-hidden="true" />
                                Unduh data untuk templat BPA1
                            </a>
                        </Button>
                        <Button as-child variant="outline">
                            <a :href="payrollRoutes.withholdingFile(year)" download>
                                <DownloadIcon aria-hidden="true" />
                                Unduh angka setahun
                            </a>
                        </Button>
                    </div>
                </div>
                <CardDescription>
                    {{ periods.length }} periode terkunci pada {{ year }}. {{ settled }} dari {{ rows.length }}
                    karyawan sudah selesai satu tahun pajak.
                </CardDescription>
            </CardHeader>
            <CardContent data-tour="data-tahunan">
                <Empty v-if="!rows.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><FileSpreadsheetIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada PPh 21 pada {{ year }}</EmptyTitle>
                        <EmptyDescription>
                            Data muncul setelah periode yang menghitung PPh 21 dikunci.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Karyawan</TableHead>
                            <TableHead>Status</TableHead>
                            <TableHead class="text-right">Bruto</TableHead>
                            <TableHead class="text-right">PKP</TableHead>
                            <TableHead class="text-right">PPh terutang</TableHead>
                            <TableHead class="text-right">Sudah dipotong</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in rows" :key="one.number">
                            <TableCell>
                                {{ one.name }}
                                <span class="block text-xs text-muted-foreground">{{ one.number }}</span>
                            </TableCell>
                            <TableCell>
                                <Badge v-if="one.settled" variant="outline">{{ one.status }}</Badge>
                                <Badge v-else variant="secondary">Menunggu periode terakhir</Badge>
                                <span v-if="!one.has_tax_id" class="block text-xs text-muted-foreground">
                                    NPWP dan NIK kosong
                                </span>
                            </TableCell>
                            <TableCell class="text-right tabular-nums">{{ money(one.gross) }}</TableCell>
                            <TableCell class="text-right tabular-nums">{{ money(one.taxable) }}</TableCell>
                            <TableCell class="text-right tabular-nums">{{ money(one.owed) }}</TableCell>
                            <TableCell class="text-right tabular-nums">{{ money(one.withheld) }}</TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <FilingGuide />
    </div>
</template>
