<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { UsersIcon } from '@lucide/vue';
import { computed } from 'vue';

import { employeeRoutes } from '@/domains/employees';
import StartingActions from '@/shared/components/feedback/StartingActions.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import {
    Empty,
    EmptyContent,
    EmptyDescription,
    EmptyHeader,
    EmptyMedia,
    EmptyTitle,
} from '@/shared/components/ui/empty';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import DelegationCard from '../../components/DelegationCard.vue';
import RouteSteps from '../../components/RouteSteps.vue';
import type { Colleague, Delegation, Person, TeamMember } from '../../types';

const props = defineProps<{
    tenant: string;
    /** The signed-in person's own record, when one is linked. */
    me: Person | null;
    members: TeamMember[];
    colleagues: Colleague[];
    delegations: Delegation[];
}>();

/** Everyone a route or a delegation on this page may name. */
const known = computed(() => [...(props.me ? [props.me] : []), ...props.members, ...props.colleagues]);

const page = usePage();
const { can } = useWorkspace();
const addSelf = computed(() =>
    can('employees.create') ? { label: 'Tambah data saya', href: employeeRoutes.create } : null,
);

const guide = {
    id: 'tim-saya',
    tour: [
        {
            target: 'tautkan',
            title: 'Belum bisa dipakai',
            text: 'Akun perlu tertaut ke data karyawan dulu. Tombol ini membawa Anda ke langkahnya.',
        },
        {
            target: 'anggota',
            title: 'Anggota tim',
            text: 'Orang yang melapor kepada Anda, beserta siapa yang menyetujui permintaan mereka.',
        },
        {
            target: 'delegasi',
            title: 'Delegasi',
            text: 'Saat akan berhalangan, serahkan persetujuan kepada rekan untuk masa itu.',
        },
    ],
    steps: [
        'Di sini tampil orang yang melapor kepada Anda hari ini, langsung maupun sebagai atasan matriks.',
        'Rute persetujuan menunjukkan siapa yang menyetujui permintaan tiap anggota tim.',
        'Saat Anda akan berhalangan, delegasikan persetujuan kepada rekan untuk masa itu.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Tim saya" description="Bawahan Anda dan delegasi persetujuan." />

    <Empty v-if="!me">
        <EmptyHeader>
            <EmptyMedia variant="icon"><UsersIcon /></EmptyMedia>
            <EmptyTitle>Akun Anda belum tertaut ke data karyawan</EmptyTitle>
            <EmptyDescription>
                {{ addSelf ? 'Tambahkan atau tautkan data Anda' : 'Minta HR menambahkan atau menautkan data karyawan' }}
                untuk {{ page.props.auth.user?.email }} agar tim Anda tampil di sini.
            </EmptyDescription>
        </EmptyHeader>
        <EmptyContent>
            <StartingActions data-tour="tautkan" :action="addSelf" />
        </EmptyContent>
    </Empty>

    <div v-else class="grid items-start gap-6 xl:grid-cols-3">
        <Card data-tour="anggota" class="xl:col-span-2">
            <CardHeader>
                <h2 class="text-base font-medium">Anggota tim ({{ members.length }})</h2>
            </CardHeader>
            <CardContent>
                <Empty v-if="!members.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><UsersIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada yang melapor kepada Anda</EmptyTitle>
                        <EmptyDescription>Garis atasan diajukan HR dan berlaku setelah disetujui.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <ul v-else class="divide-y">
                    <li v-for="member in members" :key="member.id" class="flex flex-col gap-2 py-3">
                        <div class="flex flex-wrap items-center gap-2">
                            <span class="font-medium">{{ member.name }}</span>
                            <span class="text-sm text-muted-foreground">
                                {{ member.position ?? 'Jabatan belum diisi' }} · {{ member.number }}
                            </span>
                            <Badge variant="secondary">
                                {{ member.kind === 'matrix' ? 'Matriks' : 'Bawahan langsung' }}
                            </Badge>
                        </div>
                        <RouteSteps :route="member.route" :people="known" />
                    </li>
                </ul>
            </CardContent>
        </Card>

        <DelegationCard
            data-tour="delegasi"
            :tenant="tenant"
            :delegations="delegations"
            :people="known"
            :manager="me.id"
            can-manage
        />
    </div>
</template>
