<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { MessageSquareHeartIcon, PlusIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Tabs, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { performanceRoutes } from '../../api/performance';
import FeedbackDialog from '../../components/FeedbackDialog.vue';
import FeedbackList from '../../components/FeedbackList.vue';
import { useFeedbackForm } from '../../composables/useFeedback';
import type { Feedback, FeedbackTab, PersonOption } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    has_record: boolean;
    has_reports: boolean;
    tab: FeedbackTab;
    items: Feedback[];
    next: number | null;
    /** Whether this is past the newest page. */
    older: boolean;
    recipients: PersonOption[];
}>();

const writer = useFeedbackForm(props.tenant, 'recipient');

const tabs = computed(() => [
    { value: 'received', label: 'Diterima' },
    { value: 'sent', label: 'Terkirim' },
    ...(props.has_reports ? [{ value: 'team', label: 'Tim saya' }] : []),
]);
const choose = (tab: string | number) => router.get(performanceRoutes.feedbackPage(String(tab)));
const empty = computed(
    () =>
        ({
            received: 'Umpan balik untuk Anda tampil di sini.',
            sent: 'Yang Anda kirim tampil di sini.',
            team: 'Yang dibagikan kepada Anda sebagai atasan tampil di sini.',
        })[props.tab],
);

const guide = {
    id: 'performance-feedback',
    tour: [
        { target: 'beri', title: 'Beri umpan balik', text: 'Pilih orangnya dan siapa yang boleh membaca.' },
        { target: 'tab', title: 'Daftar', text: 'Yang Anda terima, yang Anda kirim, dan milik tim.' },
        { target: 'daftar', title: 'Isi', text: 'Setiap tulisan menyebut siapa yang boleh membacanya.' },
    ],
    steps: [
        'Pilih orang, tentukan siapa yang boleh membaca, lalu kirim.',
        'Umpan balik "hanya penerima" tidak bisa dibaca atasan maupun HR.',
        'Anda bisa menghapus tulisan Anda sendiri.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Umpan balik" description="Masukan yang diberikan dan diterima.">
        <template #actions>
            <Button v-if="has_record && recipients.length" data-tour="beri" @click="writer.ask()">
                <PlusIcon aria-hidden="true" />
                Beri umpan balik
            </Button>
        </template>
    </PageHeader>

    <div class="flex min-w-0 flex-col gap-4">
        <Notice v-if="!has_record" tone="warning"> Akun Anda belum terhubung ke data karyawan. Hubungi HR. </Notice>

        <Tabs :model-value="tab" data-tour="tab" @update:model-value="choose">
            <TabsList>
                <TabsTrigger v-for="one in tabs" :key="one.value" :value="one.value">{{ one.label }}</TabsTrigger>
            </TabsList>
        </Tabs>

        <div data-tour="daftar" class="flex min-w-0 flex-col gap-3">
            <Empty v-if="!items.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><MessageSquareHeartIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada umpan balik</EmptyTitle>
                    <EmptyDescription>{{ empty }}</EmptyDescription>
                </EmptyHeader>
            </Empty>
            <FeedbackList v-else :tenant="tenant" :items="items" />
            <div class="flex flex-wrap gap-2">
                <Button v-if="older" as-child variant="ghost">
                    <Link :href="performanceRoutes.feedbackPage(tab)">Kembali ke terbaru</Link>
                </Button>
                <Button v-if="next" as-child variant="outline">
                    <Link :href="performanceRoutes.feedbackPage(tab, next)">Lihat yang lebih lama</Link>
                </Button>
            </div>
        </div>
    </div>

    <FeedbackDialog :writer="writer" :people="recipients" title="Beri umpan balik" />
</template>
