<script setup lang="ts">
import { Link, useForm } from '@inertiajs/vue3';
import { ListChecksIcon, MailIcon, UserRoundCheckIcon, UserRoundIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import { accessLabels, employeeRoutes, type AccessState } from '@/domains/employees';
import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { formatDate } from '@/shared/lib/format';
import { onboardingRoutes } from '../../api/onboarding';
import TaskList from '../../components/TaskList.vue';
import type { Assignee, NewEmployee, OnboardingTask } from '../../types/onboarding';

const props = defineProps<{
    tenant: string;
    conversion_id: number;
    /** Whether the record was made or an existing one linked. */
    mode: 'created' | 'linked';
    start_date: string;
    employee: NewEmployee;
    access_state: AccessState;
    tasks: OnboardingTask[];
    assignees: Assignee[];
    managers: Assignee[];
    can: { activate: boolean; invite: boolean; view_employee: boolean; payroll: boolean };
}>();

const form = useForm({ tenant: props.tenant });
const activating = ref(false);
const refusal = computed(() => (form.errors as Record<string, string | undefined>).action);
const done = computed(() => props.tasks.filter((task) => task.done).length);

function activate() {
    form.post(onboardingRoutes.activation(props.conversion_id), {
        preserveScroll: true,
        onFinish: () => (activating.value = false),
    });
}

const invite = () => form.post(onboardingRoutes.invitation(props.conversion_id), { preserveScroll: true });

const guide = computed(() => ({
    id: 'ats-onboarding-employee',
    tour: [
        { target: 'status', title: 'Status', text: 'Hari pertama, akses masuk, dan jumlah tugas yang selesai.' },
        {
            target: 'tugas',
            title: 'Tugas',
            text: 'Beri penanggung jawab, selesaikan, dan unduh buktinya. Tugas bersyarat menunggu prasyaratnya.',
        },
    ],
    steps: [
        'Beri setiap tugas IT, umum, dan HR penanggung jawab yang berizin mengerjakan onboarding.',
        'Karyawan baru menyerahkan dokumennya sendiri setelah bisa masuk; sebelum itu HR dapat melakukannya.',
        ...(props.can.invite ? ['Kirim undangan masuk paling cepat seminggu sebelum hari pertama.'] : []),
        ...(props.employee.waiting ? ['Statusnya berubah menjadi aktif sendiri pada tanggal mulai.'] : []),
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="employee.name"
        :description="[employee.number, employee.position, employee.department].filter(Boolean).join(' · ')"
        :back="{ href: onboardingRoutes.board, label: 'Onboarding' }"
    >
        <template #actions>
            <Button v-if="can.view_employee" as-child variant="outline">
                <Link :href="employeeRoutes.show(employee.id)">
                    <UserRoundIcon aria-hidden="true" />
                    Data karyawan
                </Link>
            </Button>
            <Button v-if="can.invite" variant="outline" :disabled="form.processing" @click="invite">
                <MailIcon aria-hidden="true" />
                Undang masuk
            </Button>
            <Button v-if="can.activate" @click="activating = true">
                <UserRoundCheckIcon aria-hidden="true" />
                Aktifkan sekarang
            </Button>
        </template>
    </PageHeader>

    <div data-tour="status" class="mb-4 flex flex-wrap items-center gap-2">
        <Badge v-if="employee.left" variant="destructive">Sudah keluar</Badge>
        <Badge v-else-if="employee.waiting" variant="secondary">Belum mulai</Badge>
        <Badge v-else>Aktif</Badge>
        <Badge variant="outline">Mulai {{ formatDate(start_date) }}</Badge>
        <Badge variant="outline">Akses: {{ accessLabels[access_state] }}</Badge>
        <Badge variant="outline">{{ done }} dari {{ tasks.length }} tugas selesai</Badge>
        <Badge v-if="mode === 'linked'" variant="outline">Ditautkan ke data lama</Badge>
    </div>

    <Notice v-if="refusal" tone="danger" class="mb-4">{{ refusal }}</Notice>

    <Card data-tour="tugas">
        <CardHeader>
            <h2 class="text-base font-medium">Tugas onboarding</h2>
        </CardHeader>
        <CardContent>
            <Empty v-if="!tasks.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><ListChecksIcon /></EmptyMedia>
                    <EmptyTitle>Tidak ada tugas</EmptyTitle>
                    <EmptyDescription>Templat yang dipakai tidak membuat tugas.</EmptyDescription>
                </EmptyHeader>
            </Empty>
            <TaskList
                v-else
                :tenant="tenant"
                :tasks="tasks"
                :assignees="assignees"
                :managers="managers"
                :paying="can.payroll"
            />
        </CardContent>
    </Card>

    <ConfirmDialog
        v-model:open="activating"
        title="Aktifkan sekarang?"
        description="Tanggal masuk menjadi hari ini dan karyawan ini dihitung bekerja mulai sekarang."
        confirm-label="Aktifkan"
        :processing="form.processing"
        @confirm="activate"
    />
</template>
