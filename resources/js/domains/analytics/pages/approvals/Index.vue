<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import ExportQueue from '../../components/ExportQueue.vue';
import type { Awaiting } from '../../types';

const props = defineProps<{
    tenant: string;
    can: { approve: boolean; keep: boolean };
    /** Not there until the server has read them. */
    awaiting?: Awaiting[];
    standing?: Awaiting[];
}>();

const page = usePage();
const allowed = computed(() => props.can.approve || props.can.keep);
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);

const guide = computed(() => ({
    id: 'persetujuan-ekspor',
    tour: [
        ...(props.can.approve
            ? [
                  {
                      target: 'menunggu',
                      title: 'Menunggu Anda',
                      text: 'Permintaan ekspor orang lain yang butuh persetujuan Anda. Setujui atau tolak.',
                  },
              ]
            : []),
        {
            target: 'berlaku',
            title: 'Izin yang masih berlaku',
            text: 'Izin unduh yang sudah disetujui dan belum dipakai. Cabut bila tidak lagi pantas.',
        },
    ],
    steps: [
        ...(props.can.approve
            ? [
                  'Periksa pengaju dan keperluannya, lalu Setujui atau Tolak. Anda tidak bisa memutuskan permintaan sendiri.',
              ]
            : []),
        props.can.keep
            ? 'Sebagai pengelola jejak audit, Anda dapat mencabut izin unduh mana pun yang belum dipakai.'
            : 'Anda dapat mencabut izin unduh yang Anda setujui sendiri, selama belum dipakai.',
    ],
}));
</script>

<template>
    <PageHeader
        title="Persetujuan ekspor"
        description="Putuskan permintaan berkas laporan yang butuh persetujuan, dan cabut izin unduh yang belum dipakai."
        :guide="guide"
    />

    <Notice v-if="!allowed" tone="warning"
        >Anda tidak punya izin memutuskan atau mencabut ekspor di organisasi ini.</Notice
    >
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.export" tone="danger">{{ problems.export }}</Notice>
        <ExportQueue v-if="can.approve" data-tour="menunggu" kind="waiting" :tenant="tenant" :items="awaiting" />
        <ExportQueue data-tour="berlaku" kind="standing" :tenant="tenant" :items="standing" />
    </div>
</template>
