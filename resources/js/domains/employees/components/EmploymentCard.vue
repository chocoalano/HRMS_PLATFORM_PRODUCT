<script setup lang="ts">
import { DatePicker } from '@/shared/components/ui/date-picker';
import { OptionSelect } from '@/shared/components/ui/select';
import { usePage } from '@inertiajs/vue3';
import { PlusIcon } from '@lucide/vue';
import { computed, watch } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDate } from '@/shared/lib/format';
import { useEmploymentActions } from '../composables/useEmploymentActions';
import {
    changeStateLabels,
    documentKindLabels,
    employmentTypeLabels,
    endingTypes,
    exits,
    movementLabels,
} from '../schemas/labels';
import type {
    EmployeeDocument,
    Employment,
    EmploymentChange,
    EmploymentChoices,
    EmploymentType,
    Movement,
} from '../types';

const props = defineProps<{
    tenant: string;
    employeeId: number;
    employment: Employment;
    /** The employee's papers, one of which a change may rest on. */
    documents: EmployeeDocument[];
    choices: EmploymentChoices;
    canUpdate: boolean;
}>();

// The report on ending contracts links here with the movement already chosen.
const wanted = new URL(usePage().url, 'http://localhost').searchParams.get('movement') ?? '';
const chosen = props.canUpdate && Object.hasOwn(movementLabels, wanted) ? (wanted as Movement) : null;

const { recording, record, save, cancelling, cancellation, startCancelling, cancel } = useEmploymentActions(
    props.tenant,
    () => props.employeeId,
    chosen,
);

// Most changes keep the agreement, so the form starts from the one in force.
if (props.employment.current) {
    record.employment_type = props.employment.current.employment_type;
}

const leaving = computed(() => exits.includes(record.movement as Movement));
// What was ticked for an ending is not sent with another kind of change.
watch(leaving, (now) => {
    if (!now) {
        record.never_started = false;
    }
});
const ends = computed(() => !leaving.value && endingTypes.includes(record.employment_type as EmploymentType));

const movements = Object.entries(movementLabels).map(([value, label]) => ({ value, label }));
const keep = { value: '', label: 'Tidak berubah' };
const names = (list: string[]) => [keep, ...list.map((name) => ({ value: name, label: name }))];
const departments = computed(() => names(props.choices.departments));
const positions = computed(() => names(props.choices.positions));
const branches = computed(() => [
    keep,
    ...props.choices.branches.map((branch) => ({ value: String(branch.id), label: branch.name })),
]);
const managers = computed(() => [
    keep,
    ...props.choices.people
        .filter((person) => person.id !== props.employeeId)
        .map((person) => ({ value: String(person.id), label: `${person.name} (${person.number})` })),
]);
/** Why calling a change off was refused, when it was not about the reason given. */
const refused = computed(() => (cancellation.errors as Record<string, string | undefined>).change);

const managerName = (id: number) =>
    props.choices.people.find((person) => person.id === id)?.name ?? 'sudah tidak bekerja';

/** A removed paper is no longer in the list. */
function documentName(id: number) {
    return props.documents.find((document) => document.id === id)?.name ?? 'sudah dihapus';
}

const papers = computed(() => [
    { value: '', label: 'Tidak ada' },
    ...props.documents.map((document) => ({
        value: String(document.id),
        label: `${documentKindLabels[document.kind]} · ${document.name}`,
    })),
]);

/** What a change names besides its type: the end of the agreement, the new position and department. */
function details(change: EmploymentChange) {
    return [
        change.contract_end && `Berakhir ${formatDate(change.contract_end)}`,
        change.position && `Jabatan: ${change.position}`,
        change.department && `Departemen: ${change.department}`,
        change.branch && `Cabang: ${change.branch}`,
        change.manager_id && `Atasan baru: ${managerName(change.manager_id)}`,
        change.prorate && change.affects_salary && 'Gaji dihitung prorata',
        change.decision_note && `Catatan keputusan: ${change.decision_note}`,
        change.affects_salary && 'Memengaruhi gaji',
        change.never_started && 'Tidak pernah masuk kerja',
        change.document_id && `Dokumen dasar: ${documentName(change.document_id)}`,
    ].filter(Boolean);
}

const types = Object.entries(employmentTypeLabels).map(([value, label]) => ({ value, label }));
</script>

<template>
    <Card id="hubungan-kerja">
        <CardHeader class="flex flex-wrap items-center justify-between gap-2">
            <h2 class="text-base font-medium">Hubungan kerja</h2>
            <Button v-if="canUpdate && !recording" variant="outline" size="sm" @click="recording = true">
                <PlusIcon aria-hidden="true" />
                Catat perubahan
            </Button>
        </CardHeader>
        <CardContent class="flex flex-col gap-5">
            <div v-if="employment.current" class="flex flex-col gap-1">
                <p class="font-medium">{{ employmentTypeLabels[employment.current.employment_type] }}</p>
                <p class="text-sm text-muted-foreground">
                    Sejak {{ formatDate(employment.current.effective_date) }}
                    <template v-if="employment.current.contract_end">
                        · berakhir {{ formatDate(employment.current.contract_end) }}
                    </template>
                </p>
            </div>

            <form v-if="recording" class="flex flex-col gap-4 rounded-md border p-4" @submit.prevent="save">
                <Notice tone="info">
                    Perubahan baru berlaku setelah disetujui orang lain di halaman Persetujuan.
                </Notice>
                <div class="grid gap-4 sm:grid-cols-2">
                    <div class="flex flex-col gap-2 sm:col-span-2">
                        <Label for="movement">Jenis perubahan</Label>
                        <OptionSelect id="movement" v-model="record.movement" class="w-full" :options="movements" />
                        <p v-if="record.errors.movement" class="text-sm text-destructive">
                            {{ record.errors.movement }}
                        </p>
                    </div>
                    <div v-if="!leaving" class="flex flex-col gap-2">
                        <Label for="employment_type">Jenis hubungan kerja</Label>
                        <OptionSelect
                            id="employment_type"
                            v-model="record.employment_type"
                            class="w-full"
                            :options="types"
                        />
                        <p v-if="record.errors.employment_type" class="text-sm text-destructive">
                            {{ record.errors.employment_type }}
                        </p>
                    </div>
                    <div class="flex flex-col gap-2">
                        <Label for="effective_date">Berlaku mulai</Label>
                        <DatePicker id="effective_date" v-model="record.effective_date" />
                        <p v-if="record.errors.effective_date" class="text-sm text-destructive">
                            {{ record.errors.effective_date }}
                        </p>
                    </div>
                    <div v-if="ends" class="flex flex-col gap-2">
                        <Label for="contract_end">Berakhir pada</Label>
                        <DatePicker id="contract_end" v-model="record.contract_end" />
                        <p v-if="record.errors.contract_end" class="text-sm text-destructive">
                            {{ record.errors.contract_end }}
                        </p>
                    </div>
                    <div v-if="!leaving" class="flex flex-col gap-2">
                        <Label for="new_position">Jabatan baru (opsional)</Label>
                        <OptionSelect
                            v-if="choices.positions.length"
                            id="new_position"
                            v-model="record.position"
                            class="w-full"
                            :options="positions"
                        />
                        <Input v-else id="new_position" v-model="record.position" autocomplete="off" />
                        <p v-if="record.errors.position" class="text-sm text-destructive">
                            {{ record.errors.position }}
                        </p>
                    </div>
                    <div v-if="!leaving" class="flex flex-col gap-2">
                        <Label for="new_department">Departemen baru (opsional)</Label>
                        <OptionSelect
                            v-if="choices.departments.length"
                            id="new_department"
                            v-model="record.department"
                            class="w-full"
                            :options="departments"
                        />
                        <Input v-else id="new_department" v-model="record.department" autocomplete="off" />
                        <p v-if="record.errors.department" class="text-sm text-destructive">
                            {{ record.errors.department }}
                        </p>
                    </div>
                    <div v-if="!leaving && choices.branches.length" class="flex flex-col gap-2">
                        <Label for="new_branch">Cabang baru (opsional)</Label>
                        <OptionSelect id="new_branch" v-model="record.branch_id" class="w-full" :options="branches" />
                        <p v-if="record.errors.branch_id" class="text-sm text-destructive">
                            {{ record.errors.branch_id }}
                        </p>
                    </div>
                    <div v-if="!leaving && choices.people.length > 1" class="flex flex-col gap-2">
                        <Label for="new_manager">Atasan baru (opsional)</Label>
                        <OptionSelect id="new_manager" v-model="record.manager_id" class="w-full" :options="managers" />
                        <p v-if="record.errors.manager_id" class="text-sm text-destructive">
                            {{ record.errors.manager_id }}
                        </p>
                    </div>
                    <div v-if="documents.length" class="flex flex-col gap-2">
                        <Label for="change_document">Dokumen dasar (opsional)</Label>
                        <OptionSelect
                            id="change_document"
                            v-model="record.document_id"
                            class="w-full"
                            :options="papers"
                        />
                        <p v-if="record.errors.document_id" class="text-sm text-destructive">
                            {{ record.errors.document_id }}
                        </p>
                    </div>
                    <Label class="flex items-center gap-2 font-normal sm:col-span-2">
                        <Checkbox v-model="record.affects_salary" />
                        Perubahan ini memengaruhi gaji (nominalnya diatur di Payroll)
                    </Label>
                    <Label
                        v-if="leaving"
                        class="flex items-start gap-2 font-normal sm:col-span-2"
                        data-tour="tidak-masuk"
                    >
                        <Checkbox v-model="record.never_started" class="mt-0.5" />
                        <span class="flex flex-col gap-1">
                            <span class="font-medium">Tidak pernah masuk kerja</span>
                            <span class="text-sm text-muted-foreground">
                                Bila orang ini berasal dari rekrutmen, kursi lowongan asalnya dibuka lagi saat perubahan
                                ini diterapkan.
                            </span>
                        </span>
                    </Label>
                    <div class="flex flex-col gap-2 sm:col-span-2">
                        <Label for="change_reason">Alasan</Label>
                        <Textarea id="change_reason" v-model="record.reason" rows="2" required />
                        <p v-if="record.errors.reason" class="text-sm text-destructive">{{ record.errors.reason }}</p>
                    </div>
                </div>
                <div class="flex flex-wrap gap-2">
                    <Button type="submit" :disabled="record.processing">
                        {{ record.processing ? 'Mengirim…' : 'Ajukan perubahan' }}
                    </Button>
                    <Button type="button" variant="outline" :disabled="record.processing" @click="recording = false">
                        Tutup
                    </Button>
                </div>
            </form>

            <Notice v-if="refused" tone="danger">{{ refused }}</Notice>

            <ol v-if="employment.history.length" class="flex flex-col divide-y">
                <li v-for="change in employment.history" :key="change.id" class="flex flex-col gap-2 py-3 first:pt-0">
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <p class="text-sm font-medium">
                            {{ formatDate(change.effective_date) }} · {{ movementLabels[change.movement] }} ·
                            {{ employmentTypeLabels[change.employment_type] }}
                        </p>
                        <Badge variant="secondary">{{ changeStateLabels[change.state] }}</Badge>
                    </div>
                    <p v-if="details(change).length" class="text-sm">{{ details(change).join(' · ') }}</p>
                    <p class="text-sm break-words text-muted-foreground">{{ change.reason }}</p>
                    <p v-if="change.cancel_reason" class="text-sm break-words text-muted-foreground">
                        Dibatalkan karena: {{ change.cancel_reason }}
                    </p>

                    <template v-if="canUpdate && (change.state === 'waiting' || change.state === 'proposed')">
                        <form
                            v-if="cancelling === change.id"
                            class="flex flex-col gap-2"
                            @submit.prevent="cancel(change.id)"
                        >
                            <Label for="cancel_reason">Alasan pembatalan</Label>
                            <Input id="cancel_reason" v-model="cancellation.reason" required autocomplete="off" />
                            <p v-if="cancellation.errors.reason" class="text-sm text-destructive">
                                {{ cancellation.errors.reason }}
                            </p>
                            <div class="flex flex-wrap gap-2">
                                <Button
                                    type="submit"
                                    variant="destructive"
                                    size="sm"
                                    :disabled="cancellation.processing"
                                >
                                    {{ cancellation.processing ? 'Membatalkan…' : 'Ya, batalkan' }}
                                </Button>
                                <Button type="button" variant="outline" size="sm" @click="cancelling = null">
                                    Tidak jadi
                                </Button>
                            </div>
                        </form>
                        <Button
                            v-else
                            variant="outline"
                            size="sm"
                            class="self-start"
                            @click="startCancelling(change.id)"
                        >
                            Batalkan
                        </Button>
                    </template>
                </li>
            </ol>
            <p v-else class="text-sm text-muted-foreground">Belum ada catatan hubungan kerja.</p>
        </CardContent>
    </Card>
</template>
