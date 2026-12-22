<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { ClockIcon, NetworkIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { formatDate } from '@/shared/lib/format';
import { organizationRoutes } from '../../api/routes';
import DelegationCard from '../../components/DelegationCard.vue';
import { usePeople } from '../../composables/usePeople';
import { useReportingLines } from '../../composables/useReportingLines';
import type { Colleague, Delegation, PendingLine, PlacedPerson } from '../../types';

const props = defineProps<{
    tenant: string;
    /** The day the chart is drawn for. */
    date: string;
    people: PlacedPerson[];
    /** Still to start: not drawn, though a manager can be proposed for them before the day. */
    joining?: Colleague[];
    pending: PendingLine[];
    delegations: Delegation[];
    can: { manage: boolean };
}>();

const { lineForm, propose, ending, endForm, startEnding, end } = useReportingLines(props.tenant);
const { name, choices } = usePeople(() => [
    ...props.people,
    ...(props.joining ?? []).map((person) => ({ ...person, name: `${person.name} (Belum mulai)` })),
]);
/** Only someone already working can be named as the one who approves. */
const { choices: working } = usePeople(() => props.people);

/** The people as a tree, each after their manager, with how deep they sit. */
const tree = computed(() => {
    const here = new Set(props.people.map((person) => person.id));
    const rows: { person: PlacedPerson; depth: number }[] = [];
    const seen = new Set<number>();
    const walk = (person: PlacedPerson, depth: number) => {
        if (seen.has(person.id)) {
            return;
        }
        seen.add(person.id);
        rows.push({ person, depth });
        props.people.filter((one) => one.manager_id === person.id).forEach((one) => walk(one, depth + 1));
    };
    props.people.filter((one) => one.manager_id === null || !here.has(one.manager_id)).forEach((one) => walk(one, 0));
    // Anyone left is in a circle of managers: they still have to be seen.
    props.people.forEach((one) => walk(one, 0));

    return rows;
});

const linked = computed(() => props.people.some((person) => person.manager_id !== null));

const employees = computed(() => [{ value: '', label: 'Pilih karyawan' }, ...choices.value]);
const managers = computed(() => [
    { value: '', label: lineForm.kind === 'primary' ? 'Tanpa atasan' : 'Pilih atasan' },
    ...working.value.filter((one) => one.value !== lineForm.employee_id),
]);
const kinds = [
    { value: 'primary', label: 'Atasan utama (menyetujui)' },
    { value: 'matrix', label: 'Atasan matriks (garis putus-putus)' },
];

function showOn(date: string) {
    router.get(organizationRoutes.chart, date ? { date } : {}, { preserveScroll: true });
}

const guide = {
    id: 'bagan-atasan',
    tour: [
        {
            target: 'susunan',
            title: 'Susunan atasan',
            text: 'Siapa melapor kepada siapa. Ganti tanggal untuk melihat susunan hari lain.',
        },
        {
            target: 'usul',
            title: 'Usulkan atasan',
            text: 'Isi atasan, tanggal berlaku, dan alasannya. Orang lain harus menyetujuinya.',
        },
        {
            target: 'delegasi',
            title: 'Delegasi persetujuan',
            text: 'Saat atasan berhalangan, persetujuannya bisa dialihkan agar tidak terhenti.',
        },
    ],
    steps: [
        'Pilih tanggal untuk melihat susunan yang berlaku hari itu. Nama dan jabatan mengikuti data sekarang.',
        'Untuk mengubah atasan, ajukan usulan beserta tanggal berlaku dan alasannya. Orang lain harus menyetujuinya.',
        'Atasan utama menyetujui permintaan timnya. Atasan matriks hanya tercatat dan tidak menyetujui.',
        'Saat atasan berhalangan, buat delegasi agar persetujuan tidak terhenti.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Bagan atasan" description="Siapa melapor kepada siapa, menurut tanggal." />

    <div class="grid items-start gap-6 xl:grid-cols-3">
        <Card data-tour="susunan" class="xl:col-span-2">
            <CardHeader class="flex flex-wrap items-end justify-between gap-3">
                <h2 class="text-base font-medium">Susunan per {{ formatDate(date) }}</h2>
                <div class="flex flex-col gap-1">
                    <span class="text-xs text-muted-foreground">Lihat tanggal lain</span>
                    <DatePicker id="chart-date" :model-value="date" @update:model-value="showOn" />
                </div>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <Empty v-if="!people.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><NetworkIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada karyawan</EmptyTitle>
                        <EmptyDescription>Bagan muncul setelah data karyawan diisi.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <template v-else>
                    <Notice v-if="!linked" tone="info">
                        Belum ada garis atasan pada tanggal ini, sehingga semua orang tampil sejajar.
                    </Notice>
                    <ul class="divide-y">
                        <li
                            v-for="row in tree"
                            :key="row.person.id"
                            class="py-2"
                            :style="{ paddingInlineStart: `${row.depth * 1.5}rem` }"
                        >
                            <div class="flex flex-wrap items-center gap-2">
                                <span class="font-medium break-words">{{ row.person.name }}</span>
                                <span class="text-sm text-muted-foreground">
                                    {{ row.person.position ?? 'Jabatan belum diisi' }} · {{ row.person.number }}
                                </span>
                                <Badge v-if="!row.person.has_account" variant="outline">Belum punya akun</Badge>
                            </div>
                            <ul v-if="row.person.matrix.length" class="mt-1 flex flex-col gap-1">
                                <li
                                    v-for="line in row.person.matrix"
                                    :key="line.line_id"
                                    class="flex flex-col gap-2 text-sm"
                                >
                                    <div class="flex flex-wrap items-center gap-2">
                                        <Badge variant="secondary">Matriks: {{ name(line.manager_id) }}</Badge>
                                        <Button
                                            v-if="can.manage && ending !== line.line_id"
                                            variant="ghost"
                                            size="sm"
                                            :aria-label="`Akhiri garis matriks ${row.person.name} ke ${name(line.manager_id)}`"
                                            @click="startEnding(line.line_id)"
                                        >
                                            Akhiri
                                        </Button>
                                    </div>
                                    <form
                                        v-if="ending === line.line_id"
                                        novalidate
                                        class="grid gap-3 rounded-lg border p-3 sm:grid-cols-2"
                                        @submit.prevent="end"
                                    >
                                        <FormField
                                            id="end-day"
                                            v-slot="field"
                                            label="Hari terakhir"
                                            :error="endForm.errors.last_day"
                                            required
                                        >
                                            <DatePicker
                                                id="end-day"
                                                v-model="endForm.last_day"
                                                :aria-invalid="field.invalid"
                                                :aria-describedby="field.describedby"
                                            />
                                        </FormField>
                                        <FormField
                                            id="end-reason"
                                            v-slot="field"
                                            label="Alasan"
                                            :error="endForm.errors.reason"
                                            required
                                        >
                                            <Input
                                                id="end-reason"
                                                v-model="endForm.reason"
                                                autocomplete="off"
                                                :aria-invalid="field.invalid"
                                                :aria-describedby="field.describedby"
                                            />
                                        </FormField>
                                        <div class="flex gap-2 sm:col-span-2">
                                            <Button type="submit" size="sm" :disabled="endForm.processing">
                                                {{ endForm.processing ? 'Menyimpan…' : 'Akhiri garis' }}
                                            </Button>
                                            <Button type="button" size="sm" variant="outline" @click="ending = null">
                                                Tidak jadi
                                            </Button>
                                        </div>
                                    </form>
                                </li>
                            </ul>
                        </li>
                    </ul>
                </template>
            </CardContent>
        </Card>

        <div class="flex flex-col gap-6">
            <Card data-tour="usul" v-if="can.manage">
                <CardHeader>
                    <h2 class="text-base font-medium">Usulkan atasan</h2>
                </CardHeader>
                <CardContent>
                    <form novalidate class="flex flex-col gap-4" @submit.prevent="propose">
                        <FormField
                            id="line-employee"
                            v-slot="field"
                            label="Karyawan"
                            :error="lineForm.errors.employee_id"
                            required
                        >
                            <OptionSelect
                                id="line-employee"
                                v-model="lineForm.employee_id"
                                class="w-full"
                                :options="employees"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField id="line-kind" v-slot="field" label="Jenis garis" :error="lineForm.errors.kind">
                            <OptionSelect
                                id="line-kind"
                                v-model="lineForm.kind"
                                class="w-full"
                                :options="kinds"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField id="line-manager" v-slot="field" label="Atasan" :error="lineForm.errors.manager_id">
                            <OptionSelect
                                id="line-manager"
                                v-model="lineForm.manager_id"
                                class="w-full"
                                :options="managers"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="line-from"
                            v-slot="field"
                            label="Berlaku mulai"
                            hint="Di luar tanggal 1, penggajian dihitung per hari."
                            :error="lineForm.errors.effective_from"
                            required
                        >
                            <DatePicker
                                id="line-from"
                                v-model="lineForm.effective_from"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="line-reason"
                            v-slot="field"
                            label="Alasan"
                            :error="lineForm.errors.reason"
                            required
                        >
                            <Input
                                id="line-reason"
                                v-model="lineForm.reason"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <Button type="submit" class="self-start" :disabled="lineForm.processing">
                            {{ lineForm.processing ? 'Mengirim…' : 'Kirim usulan' }}
                        </Button>
                    </form>
                </CardContent>
            </Card>

            <Card v-if="pending.length">
                <CardHeader>
                    <h2 class="flex items-center gap-2 text-base font-medium">
                        <ClockIcon aria-hidden="true" class="size-4" />
                        Menunggu persetujuan
                    </h2>
                </CardHeader>
                <CardContent class="flex flex-col gap-3">
                    <ul class="divide-y">
                        <li v-for="line in pending" :key="line.id" class="py-2 text-sm">
                            <p class="font-medium">
                                {{ name(line.employee_id) }} →
                                {{ line.manager_id === null ? 'tanpa atasan' : name(line.manager_id) }}
                            </p>
                            <p class="text-muted-foreground">
                                {{ line.kind === 'matrix' ? 'Matriks' : 'Utama' }}, mulai
                                {{ formatDate(line.effective_from) }}. {{ line.reason }}
                            </p>
                        </li>
                    </ul>
                    <Button v-if="can.manage" as-child variant="outline" class="self-start">
                        <Link href="/employment-approvals">Putuskan di halaman Persetujuan</Link>
                    </Button>
                </CardContent>
            </Card>

            <DelegationCard
                data-tour="delegasi"
                :tenant="tenant"
                :delegations="delegations"
                :people="people"
                :can-manage="can.manage"
            />
        </div>
    </div>
</template>
