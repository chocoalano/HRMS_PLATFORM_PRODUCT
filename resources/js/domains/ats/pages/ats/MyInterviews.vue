<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { DownloadIcon, MessagesSquareIcon, UserRoundXIcon } from '@lucide/vue';
import { computed } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { pipelineRoutes } from '../../api/pipeline';
import type { MyInterview } from '../../types/pipeline';

const props = defineProps<{
    tenant: string;
    interviews: MyInterview[];
    /** Whether the account is linked to an employee record, which is what an interview names. */
    linked: boolean;
}>();

const waiting = computed(() => props.interviews.filter((one) => !one.scored).length);

const guide = {
    id: 'my-interviews',
    tour: [
        {
            target: 'daftar',
            title: 'Wawancara Anda',
            text: 'Yang belum Anda nilai tampil lebih dulu. Buka salah satu untuk mengisi penilaian.',
        },
    ],
    steps: [
        'Buka wawancara untuk melihat jadwal, kriteria, dan mengisi penilaian.',
        'Undangan .ics bisa dimasukkan ke aplikasi kalender Anda.',
        'Skor pewawancara lain baru terlihat setelah penilaian Anda terkirim.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Wawancara saya"
        description="Kandidat yang Anda wawancarai, beserta jadwal dan penilaiannya."
    />

    <Card data-tour="daftar">
        <CardContent>
            <Empty v-if="!linked">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><UserRoundXIcon /></EmptyMedia>
                    <EmptyTitle>Akun belum terhubung ke data karyawan</EmptyTitle>
                    <EmptyDescription>Wawancara ditugaskan ke karyawan. Hubungi HR.</EmptyDescription>
                </EmptyHeader>
            </Empty>
            <Empty v-else-if="!interviews.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><MessagesSquareIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada wawancara</EmptyTitle>
                    <EmptyDescription>Anda akan diberi tahu lewat lonceng saat diminta mewawancarai.</EmptyDescription>
                </EmptyHeader>
            </Empty>
            <template v-else>
                <p class="mb-2 text-sm text-muted-foreground">{{ waiting }} menunggu penilaian Anda.</p>
                <ul class="divide-y">
                    <li
                        v-for="one in interviews"
                        :key="one.id"
                        class="flex flex-col gap-2 py-3 last:pb-0 sm:flex-row sm:items-center sm:justify-between"
                    >
                        <Link
                            :href="pipelineRoutes.application(one.application_id)"
                            class="flex min-w-0 flex-col gap-1 rounded-md p-1 outline-none hover:bg-muted/50 focus-visible:ring-3 focus-visible:ring-ring/50 sm:flex-1"
                        >
                            <span class="flex flex-wrap items-center gap-2">
                                <span class="min-w-0 font-medium break-words">{{ one.candidate }}</span>
                                <Badge :variant="one.scored ? 'outline' : 'default'">
                                    {{ one.scored ? 'Sudah dinilai' : 'Belum dinilai' }}
                                </Badge>
                            </span>
                            <span class="text-sm break-words text-muted-foreground">
                                {{ one.position_title }} · {{ one.starts_at }} sampai {{ one.ends }}
                            </span>
                            <span class="text-sm break-words text-muted-foreground">{{ one.place }}</span>
                        </Link>
                        <Button as-child variant="outline" size="sm" class="w-fit">
                            <a :href="pipelineRoutes.calendar(one.id)" download>
                                <DownloadIcon aria-hidden="true" />
                                Undangan .ics
                            </a>
                        </Button>
                    </li>
                </ul>
            </template>
        </CardContent>
    </Card>
</template>
