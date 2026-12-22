<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { ClipboardCheckIcon } from '@lucide/vue';
import { computed } from 'vue';

import { organizationRoutes, RouteSteps, type Person } from '@/domains/organization';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDate } from '@/shared/lib/format';
import { employeeRoutes } from '../../api/routes';
import DecisionForm from '../../components/DecisionForm.vue';
import { useApprovals } from '../../composables/useApprovals';
import { changeStateLabels, employmentTypeLabels, exits, movementLabels } from '../../schemas/labels';
import type { Approval, EmploymentChange, PendingLine, PersonName } from '../../types';

const props = defineProps<{
    tenant: string;
    changes: Approval[];
    lines: PendingLine[];
    decided: Approval[];
    people: PersonName[];
}>();

const { decision, deciding, notes, decide } = useApprovals(props.tenant);

const byId = computed(() => new Map(props.people.map((person) => [person.id, person])));
const name = (id: number) => byId.value.get(id)?.name ?? 'Sudah dihapus';
// A route names people by id; only their names are shown.
const known = computed(() => props.people as Person[]);

/** What the change would set, in the order HR reads it. */
function details(change: EmploymentChange) {
    return [
        !exits.includes(change.movement) && `Jenis: ${employmentTypeLabels[change.employment_type]}`,
        change.position && `Jabatan: ${change.position}`,
        change.department && `Departemen: ${change.department}`,
        change.branch && `Cabang: ${change.branch}`,
        change.manager_id && `Atasan baru: ${name(change.manager_id)}`,
        change.contract_end && `Berakhir ${formatDate(change.contract_end)}`,
        change.never_started && 'Tidak pernah masuk kerja: kursi lowongan asalnya dibuka lagi',
    ].filter(Boolean);
}

/** What payroll has to do about the day it starts. */
function payroll(change: EmploymentChange) {
    if (!change.affects_salary) {
        return 'Tidak memengaruhi gaji.';
    }

    return change.prorate
        ? 'Memengaruhi gaji dan mulai di tengah periode: dihitung prorata.'
        : 'Memengaruhi gaji mulai awal periode.';
}

const error = (key: string) => (deciding.value === key ? (decision.errors.decision as string | undefined) : undefined);

const guide = {
    id: 'persetujuan-perubahan',
    tour: [
        {
            target: 'antrean',
            title: 'Belum ada antrean',
            text: 'Pengajuan yang menunggu keputusan akan muncul di sini.',
        },
        {
            target: 'perubahan',
            title: 'Perubahan kerja',
            text: 'Periksa apa yang berubah, mulai kapan, dan alasannya, lalu setujui atau tolak.',
        },
        { target: 'garis', title: 'Usulan atasan', text: 'Garis atasan baru berlaku setelah disetujui.' },
        { target: 'riwayat', title: 'Keputusan terakhir', text: 'Yang sudah diputuskan beserta hasilnya.' },
    ],
    steps: [
        'Periksa apa yang berubah, mulai kapan, alasannya, dampak ke gaji, dan siapa yang akan menyetujui setelahnya.',
        'Setujui atau tolak. Yang disetujui diterapkan pada tanggal berlakunya; yang ditolak tidak pernah diterapkan.',
        'Anda tidak bisa memutuskan pengajuan Anda sendiri atau perubahan atas diri Anda.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Persetujuan" description="Perubahan kerja dan garis atasan yang diajukan." />

    <Empty data-tour="antrean" v-if="!changes.length && !lines.length" class="mb-6">
        <EmptyHeader>
            <EmptyMedia variant="icon"><ClipboardCheckIcon /></EmptyMedia>
            <EmptyTitle>Tidak ada yang menunggu keputusan</EmptyTitle>
            <EmptyDescription>Pengajuan baru muncul di sini.</EmptyDescription>
        </EmptyHeader>
    </Empty>

    <div class="grid items-start gap-6 xl:grid-cols-2">
        <Card data-tour="perubahan" v-for="one in changes" :key="`change-${one.change.id}`">
            <CardHeader class="flex flex-wrap items-center justify-between gap-2">
                <h2 class="text-base font-medium">
                    <Link :href="employeeRoutes.show(one.employee_id)" class="underline-offset-4 hover:underline">
                        {{ name(one.employee_id) }}
                    </Link>
                </h2>
                <Badge variant="secondary">{{ movementLabels[one.change.movement] }}</Badge>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <p class="text-sm font-medium">Berlaku {{ formatDate(one.change.effective_date) }}</p>
                <ul class="text-sm">
                    <li v-for="line in details(one.change)" :key="String(line)">{{ line }}</li>
                </ul>
                <p class="text-sm break-words text-muted-foreground">{{ one.change.reason }}</p>
                <p class="text-sm">{{ payroll(one.change) }}</p>
                <div v-if="one.route" class="rounded-lg border p-3">
                    <p class="mb-1 text-sm font-medium">Rute persetujuan pada tanggal itu, sebelum perubahan ini</p>
                    <RouteSteps :route="one.route" :people="known" />
                </div>
                <DecisionForm
                    :id="`note-change-${one.change.id}`"
                    :mine="one.mine"
                    :note="notes[`change-${one.change.id}`] ?? ''"
                    :processing="decision.processing"
                    :error="error(`change-${one.change.id}`)"
                    @update:note="(value) => (notes[`change-${one.change.id}`] = value)"
                    @decide="
                        (choice) => decide(`change-${one.change.id}`, employeeRoutes.approval(one.change.id), choice)
                    "
                />
            </CardContent>
        </Card>

        <Card data-tour="garis" v-for="line in lines" :key="`line-${line.id}`">
            <CardHeader class="flex flex-wrap items-center justify-between gap-2">
                <h2 class="text-base font-medium">{{ name(line.employee_id) }}</h2>
                <Badge variant="secondary">
                    {{ line.kind === 'matrix' ? 'Garis matriks' : 'Atasan utama' }}
                </Badge>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <p class="text-sm font-medium">Berlaku {{ formatDate(line.effective_from) }}</p>
                <p class="text-sm">
                    {{ line.manager_id === null ? 'Tanpa atasan' : `Melapor kepada ${name(line.manager_id)}` }}
                </p>
                <p class="text-sm break-words text-muted-foreground">{{ line.reason }}</p>
                <DecisionForm
                    :id="`note-line-${line.id}`"
                    :mine="line.mine"
                    :note="notes[`line-${line.id}`] ?? ''"
                    :processing="decision.processing"
                    :error="error(`line-${line.id}`)"
                    @update:note="(value) => (notes[`line-${line.id}`] = value)"
                    @decide="(choice) => decide(`line-${line.id}`, organizationRoutes.lineDecision(line.id), choice)"
                />
            </CardContent>
        </Card>
    </div>

    <Card data-tour="riwayat" v-if="decided.length" class="mt-6">
        <CardHeader>
            <h2 class="text-base font-medium">Keputusan terakhir</h2>
        </CardHeader>
        <CardContent>
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead>Karyawan</TableHead>
                        <TableHead>Perubahan</TableHead>
                        <TableHead>Berlaku</TableHead>
                        <TableHead>Status</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="one in decided" :key="one.change.id">
                        <TableCell class="font-medium">{{ name(one.employee_id) }}</TableCell>
                        <TableCell>{{ movementLabels[one.change.movement] }}</TableCell>
                        <TableCell>{{ formatDate(one.change.effective_date) }}</TableCell>
                        <TableCell>{{ changeStateLabels[one.change.state] }}</TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </CardContent>
    </Card>
</template>
