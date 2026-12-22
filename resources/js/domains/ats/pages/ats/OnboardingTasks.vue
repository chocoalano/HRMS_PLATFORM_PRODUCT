<script setup lang="ts">
import { ListChecksIcon, UserRoundXIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Toolbar from '@/shared/components/layout/Toolbar.vue';
import { Card, CardContent } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import TaskList from '../../components/TaskList.vue';
import type { OnboardingTask } from '../../types/onboarding';

const props = defineProps<{
    tenant: string;
    tasks: OnboardingTask[];
    /** Whether the account is linked to an employee record, which is what a task names. */
    linked: boolean;
}>();

const filter = ref('open');
const query = ref('');
const filters = computed(() => [
    { value: 'open', label: 'Belum selesai', count: props.tasks.filter((task) => !task.done).length },
    { value: 'done', label: 'Selesai', count: props.tasks.filter((task) => task.done).length },
]);
const shown = computed(() => {
    const sought = query.value.trim().toLowerCase();

    return props.tasks.filter(
        (task) =>
            task.done === (filter.value === 'done') &&
            (!sought || `${task.title} ${task.employee}`.toLowerCase().includes(sought)),
    );
});

const guide = {
    id: 'onboarding-tasks',
    tour: [
        { target: 'saring', title: 'Saring', text: 'Yang belum selesai, atau yang sudah.' },
        {
            target: 'daftar',
            title: 'Tugas Anda',
            text: 'Tekan Selesaikan untuk menambah catatan atau berkas bukti. Tugas bersyarat menunggu prasyaratnya.',
        },
    ],
    steps: [
        'Di sini hanya tugas yang diberikan kepada Anda, termasuk dokumen yang perlu Anda serahkan sebagai karyawan baru.',
        'Selesaikan sebelum tenggat; yang terlambat diteruskan ke HR.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Tugas onboarding"
        description="Yang perlu Anda siapkan atau serahkan untuk karyawan baru."
    />

    <Card v-if="!linked">
        <CardContent>
            <Empty>
                <EmptyHeader>
                    <EmptyMedia variant="icon"><UserRoundXIcon /></EmptyMedia>
                    <EmptyTitle>Akun belum terhubung ke data karyawan</EmptyTitle>
                    <EmptyDescription>Tugas diberikan ke karyawan. Hubungi HR.</EmptyDescription>
                </EmptyHeader>
            </Empty>
        </CardContent>
    </Card>

    <template v-else>
        <div data-tour="saring" class="mb-4">
            <Toolbar
                :filters="filters"
                :filter="filter"
                :query="query"
                placeholder="Cari tugas atau nama karyawan"
                @update:filter="filter = String($event)"
                @update:query="query = String($event)"
            />
        </div>

        <Card data-tour="daftar">
            <CardContent>
                <Empty v-if="!tasks.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><ListChecksIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada tugas</EmptyTitle>
                        <EmptyDescription>Anda akan diberi tahu lewat lonceng saat mendapat tugas.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <p v-else-if="!shown.length" class="py-6 text-center text-sm text-muted-foreground" role="status">
                    Tidak ada tugas di kelompok ini.
                </p>
                <TaskList v-else :tenant="tenant" :tasks="shown" named />
            </CardContent>
        </Card>
    </template>
</template>
