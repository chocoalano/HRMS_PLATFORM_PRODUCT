<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { PrinterIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDate } from '@/shared/lib/format';
import { payrollRoutes } from '../../api/routes';
import { componentLabels, rupiah, spokenMonth, stateLabels, taxDisclaimer } from '../../schemas/labels';
import type { Breakdown, Line } from '../../types';

const props = defineProps<{ tenant: string; period: Breakdown }>();

const earnings = computed(() => props.period.lines.filter((line) => line.amount > 0));
const deductions = computed(() => props.period.lines.filter((line) => line.amount < 0));
const employer = computed(() =>
    props.period.lines.filter(
        (line) => line.component === 'employer_contribution' || line.component === 'loan_benefit',
    ),
);
const total = (lines: Line[]) => lines.reduce((sum, line) => sum + line.amount, 0);

/** Saved as a PDF from the print dialog of the browser: nothing is built on the server. */
function print() {
    window.print();
}

const guide = computed(() => ({
    id: 'payslip',
    tour: [
        {
            target: 'rincian',
            title: 'Rincian Anda',
            text: 'Tiap komponen dengan sumbernya. Potongan bertanda minus.',
        },
        {
            target: 'bersih',
            title: 'Hasil',
            text: props.period.payslip
                ? 'Jumlah semua komponen setelah BPJS dan PPh 21.'
                : 'Jumlah semua komponen, sebelum PPh 21 dan BPJS.',
        },
        ...(props.period.payslip
            ? [
                  {
                      target: 'cetak',
                      title: 'Cetak atau simpan PDF',
                      text: 'Pilih "Simpan sebagai PDF" di jendela cetak.',
                  },
              ]
            : []),
    ],
    steps: [
        'Tanyakan ke HR bila ada komponen yang tidak Anda kenali.',
        props.period.payslip
            ? 'Cetak slip ini, atau simpan sebagai PDF dari jendela cetak peramban.'
            : 'Periode ini belum menghitung PPh 21, BPJS, dan THR: yang tampil rincian upah, bukan slip gaji.',
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="`${period.payslip ? 'Slip gaji' : 'Rincian gaji'} ${spokenMonth(props.period.period)}`"
        :description="`${formatDate(props.period.from)} – ${formatDate(props.period.to)}`"
    />

    <Card class="print:border-0 print:shadow-none print:ring-0">
        <CardHeader>
            <div class="flex flex-wrap items-center justify-between gap-3">
                <div>
                    <h2 class="text-base font-medium">{{ period.employee_name }}</h2>
                    <p class="text-sm text-muted-foreground">
                        {{ period.employee_number }}
                    </p>
                </div>
                <div class="flex items-center gap-3">
                    <Badge variant="outline">{{ stateLabels[props.period.state] }}</Badge>
                    <Button
                        v-if="period.payslip"
                        type="button"
                        variant="outline"
                        class="print:hidden"
                        data-tour="cetak"
                        @click="print"
                    >
                        <PrinterIcon aria-hidden="true" />
                        Cetak atau simpan PDF
                    </Button>
                </div>
            </div>
            <CardDescription v-if="period.payslip">{{ taxDisclaimer }}</CardDescription>
            <CardDescription v-else>
                Rincian upah, bukan slip gaji: PPh 21, BPJS, dan THR tidak ikut dihitung di periode ini.
            </CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-6" data-tour="rincian">
            <template v-if="period.payslip">
                <section aria-labelledby="slip-pendapatan">
                    <h3 id="slip-pendapatan" class="mb-2 text-sm font-medium">Pendapatan</h3>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Komponen</TableHead>
                                <TableHead class="text-right">Jumlah</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow v-for="(line, at) in earnings" :key="at">
                                <TableCell>
                                    {{ componentLabels[line.component] }}
                                    <span v-if="line.detail" class="block text-xs text-muted-foreground">{{
                                        line.detail
                                    }}</span>
                                </TableCell>
                                <TableCell class="text-right tabular-nums">{{ rupiah(line.amount) }}</TableCell>
                            </TableRow>
                            <TableRow>
                                <TableCell class="font-medium">Jumlah pendapatan</TableCell>
                                <TableCell class="text-right font-medium tabular-nums">{{
                                    rupiah(total(earnings))
                                }}</TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                </section>
                <section aria-labelledby="slip-potongan">
                    <h3 id="slip-potongan" class="mb-2 text-sm font-medium">Potongan</h3>
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Komponen</TableHead>
                                <TableHead class="text-right">Jumlah</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow v-for="(line, at) in deductions" :key="at">
                                <TableCell>
                                    {{ componentLabels[line.component] }}
                                    <span v-if="line.detail" class="block text-xs text-muted-foreground">{{
                                        line.detail
                                    }}</span>
                                </TableCell>
                                <TableCell class="text-right tabular-nums">−{{ rupiah(-line.amount) }}</TableCell>
                            </TableRow>
                            <TableRow v-if="!deductions.length">
                                <TableCell colspan="2" class="text-muted-foreground">Tidak ada potongan.</TableCell>
                            </TableRow>
                            <TableRow>
                                <TableCell class="font-medium">Jumlah potongan</TableCell>
                                <TableCell class="text-right font-medium tabular-nums">
                                    {{ total(deductions) < 0 ? `−${rupiah(-total(deductions))}` : rupiah(0) }}
                                </TableCell>
                            </TableRow>
                        </TableBody>
                    </Table>
                </section>
                <section v-if="employer.length" aria-labelledby="slip-pemberi-kerja">
                    <h3 id="slip-pemberi-kerja" class="mb-2 text-sm font-medium">
                        Dibayar pemberi kerja dan kenikmatan (tidak mengubah gaji bersih)
                    </h3>
                    <ul class="flex flex-col gap-1 text-sm">
                        <li v-for="(line, at) in employer" :key="at" class="flex justify-between gap-3">
                            <span>{{ line.detail }}</span>
                            <span class="tabular-nums">{{ rupiah(line.memo) }}</span>
                        </li>
                    </ul>
                </section>
            </template>
            <Table v-else>
                <TableHeader>
                    <TableRow>
                        <TableHead>Komponen</TableHead>
                        <TableHead class="text-right">Jumlah</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="(line, at) in props.period.lines" :key="at">
                        <TableCell>
                            {{ componentLabels[line.component] }}
                            <span v-if="line.detail" class="block text-xs text-muted-foreground">{{
                                line.detail
                            }}</span>
                        </TableCell>
                        <TableCell class="text-right tabular-nums">
                            {{ line.amount < 0 ? `−${rupiah(-line.amount)}` : rupiah(line.amount) }}
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>

            <div class="flex items-center justify-between gap-3 border-t pt-4">
                <span class="text-base font-medium">{{ period.payslip ? 'Gaji bersih' : 'Jumlah' }}</span>
                <span class="text-lg font-semibold tabular-nums" data-tour="bersih">{{
                    rupiah(props.period.net)
                }}</span>
            </div>
            <Notice v-if="period.payslip" tone="info" class="print:hidden">
                Slip ini disusun dari data yang dikunci di aplikasi ini. Ini bukan bukti potong dan bukan dokumen DJP.
            </Notice>
            <Link :href="payrollRoutes.payslips" class="inline-block text-sm underline print:hidden"
                >Kembali ke daftar</Link
            >
        </CardContent>
    </Card>
</template>
