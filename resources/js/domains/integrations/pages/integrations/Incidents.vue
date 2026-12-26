<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { LifeBuoyIcon, PlusIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import IncidentCard from '../../components/IncidentCard.vue';
import IncidentForm from '../../components/IncidentForm.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import SlaTargets from '../../components/SlaTargets.vue';
import { severityGuide } from '../../schemas/incident';
import type { Incident, SlaTarget } from '../../types';

defineProps<{
    tenant: string;
    targets: SlaTarget[];
    /** Not there until the server has read it. */
    incidents?: Incident[];
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('integrations.manage'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
const opening = ref(false);

const guide = {
    id: 'integrations-incidents',
    tour: [
        {
            target: 'buka',
            title: 'Buka insiden',
            text: 'Catat gangguan yang perlu dilacak. Antrean gagal yang menumpuk membuka satu insiden otomatis.',
        },
        {
            target: 'insiden',
            title: 'Insiden',
            text: 'Tiap insiden maju dari Terbuka, Diakui, Dimitigasi, sampai Selesai, dan menyebut siapa yang membuka, mengakui, dan menyelesaikannya.',
        },
        {
            target: 'sla',
            title: 'Target SLA',
            text: 'Kosong sampai disepakati dengan klien. Jam SLA hanya tampil untuk tingkat yang targetnya terisi.',
        },
    ],
    steps: [
        severityGuide,
        'Buka insiden dengan judul yang jelas; tautkan ke langganan, pengiriman, event, atau rekonsiliasi bila ada.',
        'Akui begitu seseorang menanganinya. Mitigasi dan Selesaikan mewajibkan catatan: apa yang dilakukan. Nama pembuka, yang mengakui, dan penyelesai tampil pada insiden.',
        'Dua orang yang menekan serentak, hanya satu yang berhasil; yang lain diberi tahu bahwa keadaannya sudah berpindah.',
        'Isi Target SLA hanya setelah disepakati dengan klien. Tanpa target, tidak ada jam dan tidak ada bel pelanggaran.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Insiden dukungan"
        description="Gangguan pada sambungan ke sistem lain, dari dibuka sampai selesai."
    >
        <template #actions>
            <Button data-tour="buka" :disabled="!allowed" @click="opening = true">
                <PlusIcon aria-hidden="true" />
                Buka insiden
            </Button>
        </template>
    </PageHeader>

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin mengelola integrasi di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.incident" tone="danger">{{ problems.incident }}</Notice>
        <Notice v-if="problems.note" tone="danger">{{ problems.note }}</Notice>

        <div data-tour="insiden" class="flex flex-col gap-4">
            <LoadingRows v-if="incidents === undefined" label="Memuat insiden" />
            <Empty v-else-if="incidents.length === 0">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><LifeBuoyIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada insiden</EmptyTitle>
                    <EmptyDescription>
                        Insiden yang dibuka orang, dan yang dibuka otomatis saat antrean gagal menumpuk, tampil di sini.
                    </EmptyDescription>
                </EmptyHeader>
            </Empty>
            <IncidentCard
                v-for="incident in incidents ?? []"
                :key="incident.id"
                :tenant="tenant"
                :incident="incident"
            />
        </div>

        <SlaTargets :tenant="tenant" :targets="targets" />
    </div>

    <IncidentForm v-if="opening" v-model:open="opening" :tenant="tenant" />
</template>
