<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { computed } from 'vue';

import RetentionCard from '@/shared/components/feedback/RetentionCard.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { formatDate } from '@/shared/lib/format';
import { employeeRoutes } from '../../api/routes';
import IdentityExports from '../../components/IdentityExports.vue';
import TurnoverCard from '../../components/TurnoverCard.vue';
import { Button } from '@/shared/components/ui/button';
import { documentKindLabels, movementLabels } from '../../schemas/labels';
import type {
    EndingContract,
    IdentityExports as Exports,
    MissingDocuments,
    TurnoverMonth,
    UnreturnedAssets,
} from '../../types';

const props = defineProps<{
    tenant: string;
    contracts: EndingContract[];
    missing_documents: MissingDocuments[];
    unreturned: UnreturnedAssets[];
    turnover?: TurnoverMonth[];
    /** `null` for those who may not decide it. */
    retention?: { years: number | null } | null;
    can: { export_identities: boolean; update: boolean };
    identity_exports?: Exports | null;
}>();

function left(days: number) {
    if (days < 0) {
        return `Lewat ${-days} hari`;
    }

    return days === 0 ? 'Hari ini' : `${days} hari lagi`;
}

function decided({ decision }: EndingContract) {
    if (!decision) {
        return 'Belum diputuskan';
    }
    const movement = movementLabels[decision.movement];

    return decision.approved
        ? `Sudah diputuskan: ${movement}, berlaku ${formatDate(decision.effective_date)}`
        : `${movement} menunggu persetujuan`;
}

const guide = computed(() => ({
    id: 'laporan',
    tour: [
        {
            target: 'kontrak',
            title: 'Kontrak akan berakhir',
            text: 'Yang berakhir dalam 90 hari atau sudah lewat. Klik nama untuk menindaklanjuti.',
        },
        { target: 'berkas', title: 'Berkas belum lengkap', text: 'Karyawan aktif tanpa KTP atau kontrak kerja.' },
        {
            target: 'aset',
            title: 'Aset belum kembali',
            text: 'Barang yang masih dipegang karyawan yang sudah berhenti.',
        },
        { target: 'pergerakan', title: 'Masuk dan keluar', text: 'Dua belas bulan terakhir beserta tingkat keluar.' },
        {
            target: 'retensi',
            title: 'Retensi data',
            text: 'Kapan data identitas dan berkas mantan karyawan dihapus. Bawaannya tidak pernah.',
        },
        {
            target: 'identitas',
            title: 'Data identitas',
            text: 'Export berkas rahasia diajukan di sini dan harus disetujui orang lain.',
        },
    ],
    steps: [
        'Periksa tiap kotak, lalu klik nama karyawan untuk menindaklanjuti di halamannya.',
        'Kontrak bertulisan merah sudah lewat.',
        'Tingkat keluar adalah jumlah yang keluar dibagi rata-rata karyawan bulan itu.',
        ...(props.retention
            ? [
                  'Retensi data mati sampai Anda menyalakannya. Penghapusan tidak bisa dibatalkan; data gaji dan catatan audit tetap disimpan.',
              ]
            : []),
        ...(props.can.update
            ? ['Pada kontrak yang belum diputuskan, tekan Perpanjang atau Akhiri. Orang lain lalu harus menyetujuinya.']
            : []),
        ...(props.can.export_identities
            ? [
                  'Untuk pelaporan ke luar, ajukan export di kotak Data identitas. Orang lain harus menyetujuinya, lalu Anda punya 24 jam untuk mengunduh.',
              ]
            : []),
    ],
}));
</script>

<template>
    <PageHeader title="Laporan" description="Yang perlu ditindaklanjuti pada data karyawan." :guide="guide" />

    <div class="grid items-start gap-6 lg:grid-cols-2">
        <Card data-tour="kontrak">
            <CardHeader>
                <h2 class="text-base font-medium">Kontrak yang akan berakhir</h2>
                <CardDescription>Berakhir dalam 90 hari, atau sudah lewat.</CardDescription>
            </CardHeader>
            <CardContent>
                <ul v-if="contracts.length" class="flex flex-col divide-y">
                    <li v-for="row in contracts" :key="row.employee_id" class="flex flex-col gap-2 py-3 first:pt-0">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <Link :href="employeeRoutes.show(row.employee_id)" class="text-sm font-medium underline">
                                {{ row.full_name }} ({{ row.employee_number }})
                            </Link>
                            <p class="text-sm" :class="{ 'text-destructive': row.days_left < 0 }">
                                {{ formatDate(row.ends) }} · {{ left(row.days_left) }}
                            </p>
                        </div>
                        <p class="text-sm text-muted-foreground">
                            {{ row.manager ? `Penanggung jawab: ${row.manager}` : 'Belum ada atasan' }}
                        </p>
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <p class="text-sm">{{ decided(row) }}</p>
                            <div v-if="can.update && !row.decision" class="flex gap-2">
                                <Button as-child variant="outline" size="sm">
                                    <Link
                                        :href="employeeRoutes.decide(row.employee_id, 'renewal')"
                                        :aria-label="`Perpanjang kontrak ${row.full_name}`"
                                    >
                                        Perpanjang
                                    </Link>
                                </Button>
                                <Button as-child variant="ghost" size="sm">
                                    <Link
                                        :href="employeeRoutes.decide(row.employee_id, 'termination')"
                                        :aria-label="`Akhiri kontrak ${row.full_name}`"
                                    >
                                        Akhiri
                                    </Link>
                                </Button>
                            </div>
                        </div>
                    </li>
                </ul>
                <p v-else class="text-sm text-muted-foreground">Tidak ada kontrak yang perlu ditindaklanjuti.</p>
            </CardContent>
        </Card>

        <Card data-tour="berkas">
            <CardHeader>
                <h2 class="text-base font-medium">Berkas yang belum lengkap</h2>
                <CardDescription>Karyawan aktif tanpa KTP atau kontrak kerja.</CardDescription>
            </CardHeader>
            <CardContent>
                <ul v-if="missing_documents.length" class="flex flex-col divide-y">
                    <li
                        v-for="row in missing_documents"
                        :key="row.employee_id"
                        class="flex flex-wrap items-center justify-between gap-2 py-3 first:pt-0"
                    >
                        <Link :href="employeeRoutes.show(row.employee_id)" class="text-sm font-medium underline">
                            {{ row.full_name }} ({{ row.employee_number }})
                        </Link>
                        <p class="text-sm">{{ row.missing.map((kind) => documentKindLabels[kind]).join(', ') }}</p>
                    </li>
                </ul>
                <p v-else class="text-sm text-muted-foreground">Berkas karyawan aktif sudah lengkap.</p>
            </CardContent>
        </Card>

        <Card data-tour="aset">
            <CardHeader>
                <h2 class="text-base font-medium">Aset belum kembali</h2>
                <CardDescription>Masih dipegang karyawan yang sudah berhenti.</CardDescription>
            </CardHeader>
            <CardContent>
                <ul v-if="unreturned.length" class="flex flex-col divide-y">
                    <li v-for="row in unreturned" :key="row.employee_id" class="flex flex-col gap-1 py-3 first:pt-0">
                        <Link :href="employeeRoutes.show(row.employee_id)" class="text-sm font-medium underline">
                            {{ row.full_name }} ({{ row.employee_number }})
                        </Link>
                        <p class="text-sm">{{ row.assets.join(', ') }}</p>
                    </li>
                </ul>
                <p v-else class="text-sm text-muted-foreground">Tidak ada aset yang tertinggal.</p>
            </CardContent>
        </Card>

        <TurnoverCard v-if="turnover?.length" data-tour="pergerakan" class="lg:col-span-2" :months="turnover" />

        <RetentionCard
            v-if="retention"
            data-tour="retensi"
            :tenant="tenant"
            :action="employeeRoutes.retention"
            :years="retention.years"
            :minimum="5"
            since="berhenti"
            title="Retensi data mantan karyawan"
            description="Menghapus data identitas dan berkas karyawan yang tanggal berhentinya tercatat. Riwayat kerja, gaji, dan audit tetap."
        />

        <Card data-tour="identitas" v-if="can.export_identities && identity_exports">
            <CardHeader>
                <h2 class="text-base font-medium">Data identitas</h2>
                <CardDescription>
                    NIK, NPWP, BPJS, dan rekening bank dalam satu berkas rahasia, dengan persetujuan orang kedua.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <IdentityExports :tenant="tenant" :exports="identity_exports" />
            </CardContent>
        </Card>
    </div>
</template>
