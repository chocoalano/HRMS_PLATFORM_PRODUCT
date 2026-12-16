<script setup lang="ts">
import { UsersIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import EmployeeTaxForm from '../../components/EmployeeTaxForm.vue';
import { useEmployeeTax } from '../../composables/useStatutory';
import { contributionLabels, statutoryDisclaimer } from '../../schemas/labels';
import type { ContributionKind, TaxEmployee } from '../../types';

const props = defineProps<{
    tenant: string;
    employees: TaxEmployee[];
    statuses: string[];
    kinds: ContributionKind[];
}>();

const guide = {
    id: 'statutory-employees',
    tour: [
        {
            target: 'daftar-karyawan',
            title: 'Karyawan aktif',
            text: 'Status PTKP, ada tidaknya NPWP atau NIK, dan iuran yang tidak dikenakan.',
        },
        {
            target: 'form-pajak',
            title: 'Ubah data pajak',
            text: 'Pilih Ubah pada satu karyawan, lalu isi statusnya dan iuran yang tidak berlaku bagi dia.',
        },
    ],
    steps: [
        'Isi status PTKP semua karyawan sebelum menyusun pratinjau periode. Tanpa status, PPh 21 tidak bisa dihitung.',
        'Centang iuran yang tidak dikenakan bagi karyawan tertentu dan tulis alasannya.',
        'Centang PPh 21 ditanggung perusahaan bila pajaknya tidak dipotong dari gaji. Centang gross-up bila pajak itu juga harus dihitung sebagai penghasilan (tunjangan PPh 21).',
        'Untuk karyawan asing, centang WNA, lalu pilih subjek pajaknya. Subjek pajak luar negeri dipotong PPh Pasal 26 final 20%; yang baru menjadi atau berhenti menjadi subjek pajak dalam negeri di tengah tahun diisi tanggalnya.',
        'Status K/I dan HB tidak didukung, karena PP 58/2023 Pasal 2 ayat (4) tidak mengenalnya. Tanyakan ke konsultan pajak.',
        'NPWP dan NIK diisi di data karyawan. Halaman ini hanya menunjukkan sudah ada atau belum.',
    ],
};

const tax = useEmployeeTax(props.tenant);
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Pajak karyawan"
        description="Status PTKP, iuran yang tidak dikenakan, dan pajak yang ditanggung perusahaan."
    />

    <div class="flex flex-col gap-6">
        <Notice tone="info" title="Perhatikan">{{ statutoryDisclaimer }}</Notice>

        <EmployeeTaxForm
            v-if="tax.chosen.value"
            :employee="tax.chosen.value"
            :statuses="statuses"
            :status="tax.form.status"
            :tax-borne="tax.form.tax_borne"
            :gross-up="tax.form.gross_up"
            :foreign-national="tax.form.foreign_national"
            :residency="tax.form.residency"
            :domestic-from="tax.form.domestic_from"
            :domestic-until="tax.form.domestic_until"
            :exclusions="tax.exclusions"
            :errors="tax.form.errors"
            :left-out-error="tax.leftOutError()"
            :processing="tax.form.processing"
            @update:status="tax.form.status = $event"
            @update:tax-borne="tax.form.tax_borne = $event"
            @update:gross-up="tax.form.gross_up = $event"
            @update:foreign-national="tax.form.foreign_national = $event"
            @update:residency="tax.form.residency = $event"
            @update:domestic-from="tax.form.domestic_from = $event"
            @update:domestic-until="tax.form.domestic_until = $event"
            @save="tax.save"
            @cancel="tax.choose(null)"
        />

        <Card data-tour="daftar-karyawan">
            <CardHeader>
                <h2 class="text-base font-medium">Karyawan</h2>
                <CardDescription>Karyawan yang aktif.</CardDescription>
            </CardHeader>
            <CardContent>
                <Empty v-if="!employees.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><UsersIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada karyawan aktif</EmptyTitle>
                        <EmptyDescription>Karyawan yang aktif tampil di sini.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Karyawan</TableHead>
                            <TableHead>Status PTKP</TableHead>
                            <TableHead>NPWP / NIK</TableHead>
                            <TableHead>Tidak dikenakan</TableHead>
                            <TableHead><span class="sr-only">Tindakan</span></TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in employees" :key="one.id">
                            <TableCell>
                                {{ one.name }}
                                <span class="block text-xs text-muted-foreground">
                                    {{ one.number }}<template v-if="one.department"> · {{ one.department }}</template>
                                </span>
                            </TableCell>
                            <TableCell>
                                <Badge v-if="one.status" variant="outline">{{ one.status }}</Badge>
                                <Badge v-else variant="destructive">Belum diisi</Badge>
                                <span v-if="one.residency === 'foreign'" class="block text-xs text-muted-foreground">
                                    PPh Pasal 26 final 20%
                                </span>
                                <span v-else-if="one.foreign_national" class="block text-xs text-muted-foreground">
                                    WNA, subjek pajak dalam negeri
                                    <template v-if="one.domestic_from || one.domestic_until">
                                        ({{ one.domestic_from ?? 'awal tahun' }} sampai
                                        {{ one.domestic_until ?? 'akhir tahun' }})
                                    </template>
                                </span>
                                <span v-if="one.tax_borne" class="block text-xs text-muted-foreground">
                                    Pajak ditanggung perusahaan<template v-if="one.gross_up"> dengan gross-up</template>
                                </span>
                            </TableCell>
                            <TableCell>
                                <Badge :variant="one.has_npwp ? 'outline' : 'secondary'">
                                    {{ one.has_npwp ? 'NPWP ada' : 'NPWP kosong' }}
                                </Badge>
                                <Badge :variant="one.has_nik ? 'outline' : 'secondary'" class="ml-1">
                                    {{ one.has_nik ? 'NIK ada' : 'NIK kosong' }}
                                </Badge>
                            </TableCell>
                            <TableCell class="max-w-xs whitespace-normal">
                                <span v-if="!one.left_out.length" class="text-muted-foreground">Tidak ada</span>
                                <span v-for="out in one.left_out" :key="out.kind" class="block text-xs">
                                    {{ contributionLabels[out.kind] }}: {{ out.reason }}
                                </span>
                            </TableCell>
                            <TableCell class="text-right">
                                <Button
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    :aria-label="`Ubah data pajak ${one.name}`"
                                    @click="tax.choose(one)"
                                >
                                    Ubah
                                </Button>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>
</template>
