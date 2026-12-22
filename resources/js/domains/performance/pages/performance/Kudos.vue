<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { PartyPopperIcon, PlusIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { performanceRoutes } from '../../api/performance';
import FeedbackDialog from '../../components/FeedbackDialog.vue';
import FeedbackList from '../../components/FeedbackList.vue';
import { useFeedbackForm } from '../../composables/useFeedback';
import type { Feedback, PersonOption } from '../../types/performance';

const props = defineProps<{
    tenant: string;
    has_record: boolean;
    items: Feedback[];
    next: number | null;
    older: boolean;
    recipients: PersonOption[];
}>();

const writer = useFeedbackForm(props.tenant, 'company');

const guide = {
    id: 'performance-kudos',
    tour: [
        { target: 'kirim', title: 'Kirim kudos', text: 'Ucapkan terima kasih atau selamat kepada rekan.' },
        { target: 'dinding', title: 'Dinding kudos', text: 'Dibaca semua orang di perusahaan.' },
    ],
    steps: [
        'Pilih rekan, tulis ucapannya, lalu kirim.',
        'Kudos tampil untuk seluruh perusahaan beserta nama Anda.',
        'Penulis bisa menghapus kudos miliknya; HR bisa menurunkannya dari dinding.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Dinding kudos" description="Apresiasi untuk rekan, terlihat se-perusahaan.">
        <template #actions>
            <Button v-if="has_record && recipients.length" data-tour="kirim" @click="writer.ask()">
                <PlusIcon aria-hidden="true" />
                Kirim kudos
            </Button>
        </template>
    </PageHeader>

    <div data-tour="dinding" class="flex min-w-0 flex-col gap-4">
        <Notice v-if="!has_record" tone="warning">
            Akun Anda belum terhubung ke data karyawan, sehingga hanya bisa membaca.
        </Notice>
        <Empty v-if="!items.length">
            <EmptyHeader>
                <EmptyMedia variant="icon"><PartyPopperIcon /></EmptyMedia>
                <EmptyTitle>Belum ada kudos</EmptyTitle>
                <EmptyDescription>Jadilah yang pertama mengapresiasi rekan.</EmptyDescription>
            </EmptyHeader>
        </Empty>
        <FeedbackList v-else :tenant="tenant" :items="items" />
        <div class="flex flex-wrap gap-2">
            <Button v-if="older" as-child variant="ghost">
                <Link :href="performanceRoutes.kudos">Kembali ke terbaru</Link>
            </Button>
            <Button v-if="next" as-child variant="outline">
                <Link :href="performanceRoutes.kudosBefore(next)">Lihat yang lebih lama</Link>
            </Button>
        </div>
    </div>

    <FeedbackDialog :writer="writer" :people="recipients" title="Kirim kudos" kudos />
</template>
