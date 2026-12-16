<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { BriefcaseBusinessIcon, PlusIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Toolbar from '@/shared/components/layout/Toolbar.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { formatDate } from '@/shared/lib/format';
import { requisitionRoutes } from '../../api/requisitions';
import RequisitionForm from '../../components/RequisitionForm.vue';
import { filledOf, filterCounts, narrowed, salaryRange, statusLabels, statusVariant } from '../../schemas/labels';
import type { Department, Requisition } from '../../types/requisition';

const props = defineProps<{
    tenant: string;
    requisitions: Requisition[];
    departments: Department[];
    today: string;
    /** Whether the account has an active employee record to ask as. */
    linked: boolean;
    can: { request: boolean; see_all: boolean };
}>();

const writing = ref(false);
const filter = ref('all');
const query = ref('');
const shown = computed(() => narrowed(props.requisitions, filter.value, query.value));
const asks = computed(() => props.can.request && props.linked);

const guide = computed(() => ({
    id: 'requisitions',
    tour: [
        {
            target: 'buat',
            title: 'Buat permintaan',
            text: 'Isi posisi, jumlah orang, rentang gaji, dan target tanggalnya. Tersimpan sebagai draf sampai Anda ajukan.',
        },
        {
            target: 'saring',
            title: 'Saring daftar',
            text: 'Pilih kelompok status atau cari dengan nomor, judul, posisi, atau nama pengaju.',
        },
        {
            target: 'daftar',
            title: props.can.see_all ? 'Semua permintaan' : 'Permintaan Anda',
            text: 'Buka salah satu untuk melihat persetujuannya dan melakukan langkah berikutnya.',
        },
    ],
    steps: [
        ...(props.can.request
            ? [
                  'Buat permintaan, periksa drafnya, lalu ajukan. Atasan Anda memutuskannya di Kotak persetujuan; HR juga dapat memutuskan.',
              ]
            : []),
        props.can.see_all
            ? 'Permintaan yang disetujui dibuka untuk rekrutmen, bisa ditahan atau ditutup, dan menjadi terpenuhi saat jumlahnya tercapai.'
            : 'Anda melihat permintaan yang Anda ajukan sendiri.',
        'Rentang gaji adalah gaji kotor per bulan untuk satu orang. Tambahan orang setelah disetujui perlu permintaan baru.',
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Permintaan tenaga kerja"
        description="Usulan menambah atau mengganti orang, disetujui sebelum rekrutmen berjalan."
    >
        <template #actions>
            <Button v-if="can.request" data-tour="buat" :disabled="!linked" @click="writing = true">
                <PlusIcon aria-hidden="true" />
                Buat permintaan
            </Button>
        </template>
    </PageHeader>

    <Notice v-if="can.request && !linked" tone="warning" class="mb-6">
        Akun Anda belum terhubung ke data karyawan yang aktif, jadi belum bisa mengajukan permintaan. Hubungi HR.
    </Notice>

    <div data-tour="saring" class="mb-4">
        <Toolbar
            :filters="filterCounts(requisitions)"
            :filter="filter"
            :query="query"
            placeholder="Cari nomor, judul, atau posisi"
            @update:filter="filter = String($event)"
            @update:query="query = String($event)"
        />
    </div>

    <Card data-tour="daftar">
        <CardContent>
            <Empty v-if="!requisitions.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><BriefcaseBusinessIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada permintaan</EmptyTitle>
                    <EmptyDescription>
                        {{
                            asks
                                ? 'Buat permintaan pertama dengan tombol Buat permintaan.'
                                : 'Permintaan yang diajukan tampil di sini.'
                        }}
                    </EmptyDescription>
                </EmptyHeader>
            </Empty>
            <p v-else-if="!shown.length" class="py-6 text-center text-sm text-muted-foreground" role="status">
                Tidak ada permintaan yang cocok dengan saringan ini.
            </p>
            <ul v-else class="divide-y">
                <li v-for="one in shown" :key="one.id" class="py-3 first:pt-0 last:pb-0">
                    <Link
                        :href="requisitionRoutes.requisition(one.id)"
                        class="flex flex-col gap-1 rounded-md p-1 outline-none hover:bg-muted/50 focus-visible:ring-3 focus-visible:ring-ring/50"
                    >
                        <span class="flex flex-wrap items-center justify-between gap-2">
                            <span class="min-w-0 font-medium break-words">{{ one.title }}</span>
                            <Badge :variant="statusVariant(one.status)">{{ statusLabels[one.status] }}</Badge>
                        </span>
                        <span class="text-sm break-words text-muted-foreground">
                            {{ one.number }} · {{ one.position_title }}
                            <template v-if="one.department"> · {{ one.department }}</template>
                            <template v-if="can.see_all"> · {{ one.requester }}</template>
                        </span>
                        <span class="text-sm break-words text-muted-foreground">
                            {{ filledOf(one) }} · {{ salaryRange(one.salary_min, one.salary_max) }} · target
                            {{ formatDate(one.target_date) }}
                        </span>
                    </Link>
                </li>
            </ul>
        </CardContent>
    </Card>

    <RequisitionForm
        v-if="can.request"
        v-model:open="writing"
        :tenant="tenant"
        :today="today"
        :departments="departments"
    />
</template>
