<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { ShieldAlertIcon, UserRoundCheckIcon } from '@lucide/vue';
import { computed } from 'vue';

import { employeeRoutes, employmentTypeLabels, genderLabels } from '@/domains/employees';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { RadioGroup, RadioGroupItem } from '@/shared/components/ui/radio-group';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { onboardingRoutes } from '../../api/onboarding';
import { pipelineRoutes } from '../../api/pipeline';
import { useConversion } from '../../composables/useOnboarding';
import { mustLink, needsContractEnd, sameAsLabels } from '../../schemas/onboarding';
import type {
    ConversionAllowed,
    ConversionSubject,
    ConversionSuggestion,
    Match,
    OnRecord,
} from '../../types/onboarding';

const props = defineProps<{
    tenant: string;
    subject: ConversionSubject;
    suggestion: ConversionSuggestion;
    matches: Match[];
    on_record?: OnRecord;
    /** Why this application cannot be converted as things stand. */
    blocked: string | null;
    offer_accepted: boolean;
    /** Set once it has been converted. */
    conversion_id: number | null;
    departments: string[];
    positions: string[];
    today: string;
    can: ConversionAllowed;
}>();

const { form, errorOf, refusal, convert } = useConversion(
    props.tenant,
    () => props.subject.application_id,
    () => ({
        suggestion: props.suggestion,
        matches: props.matches,
        onRecord: props.on_record,
        offerAccepted: props.offer_accepted,
    }),
);

const creating = computed(() => form.mode === 'create');
const linkOnly = computed(() => mustLink(props.matches));
// Someone who still works here can only be linked, which whoever cannot see the record cannot do.
const working = computed(() => props.on_record === 'working');
const allowed = computed(() => (creating.value ? props.can.create && !working.value : props.can.link));
const later = computed(() => form.hire_date > props.today);
const withEmpty = (names: string[], chosen: string) => [
    { value: '', label: 'Belum ditentukan' },
    ...(chosen && !names.includes(chosen) ? [{ value: chosen, label: chosen }] : []),
    ...names.map((name) => ({ value: name, label: name })),
];
const genders = [
    { value: '', label: 'Tidak diisi' },
    ...Object.entries(genderLabels).map(([value, label]) => ({ value, label })),
];
const types = Object.entries(employmentTypeLabels).map(([value, label]) => ({ value, label }));

const guide = computed(() => ({
    id: 'ats-conversion',
    tour: [
        {
            target: 'cocok',
            title: 'Sudah tercatat?',
            text: props.on_record
                ? 'Orang ini sudah tercatat di data karyawan. Data itu hanya terlihat oleh yang berhak.'
                : 'Bila email, telepon, atau NIK-nya sama dengan karyawan yang ada, tautkan ke data itu.',
        },
        { target: 'data', title: 'Data karyawan', text: 'Terisi dari kandidat dan offer. Periksa sebelum menyimpan.' },
        {
            target: 'gaji',
            title: 'Gaji dan berkas',
            text: 'Gaji dicatat ke payroll bila Anda berhak; bila tidak, menjadi tugas untuk tim payroll.',
        },
        { target: 'simpan', title: 'Jadikan karyawan', text: 'Sekali simpan: data karyawan dan tugas onboarding.' },
    ],
    steps: [
        'Periksa data yang terisi dari kandidat dan offer yang diterima, lalu lengkapi nomor karyawan dan jenis hubungan kerja.',
        'Bila tanggal mulai belum tiba, statusnya Belum mulai sampai hari itu.',
        'Setelah disimpan, data kontak kandidat dihapus dari rekrutmen. CV dan bukti persetujuan yang tidak dipindahkan disimpan sampai masa simpan habis, lalu dihapus.',
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Jadikan karyawan"
        :description="`${subject.candidate_name} · ${subject.requisition_title} (${subject.requisition_number})`"
        :back="{ href: pipelineRoutes.application(subject.application_id), label: 'Lamaran' }"
    />

    <Card v-if="conversion_id !== null">
        <CardContent>
            <Empty>
                <EmptyHeader>
                    <EmptyMedia variant="icon"><UserRoundCheckIcon /></EmptyMedia>
                    <EmptyTitle>Sudah menjadi karyawan</EmptyTitle>
                    <EmptyDescription>Lamaran ini sudah dikonversi. Lanjutkan di onboarding.</EmptyDescription>
                </EmptyHeader>
                <Button as-child>
                    <Link :href="onboardingRoutes.employee(conversion_id)">Buka onboarding</Link>
                </Button>
            </Empty>
        </CardContent>
    </Card>

    <Card v-else-if="!can.create && !can.link">
        <CardContent>
            <Empty>
                <EmptyHeader>
                    <EmptyMedia variant="icon"><ShieldAlertIcon /></EmptyMedia>
                    <EmptyTitle>Anda belum berhak mengonversi</EmptyTitle>
                    <EmptyDescription>
                        Perlu izin menambah atau melihat data karyawan. Minta HR yang memegang izin itu.
                    </EmptyDescription>
                </EmptyHeader>
            </Empty>
        </CardContent>
    </Card>

    <form v-else novalidate class="flex flex-col gap-4" @submit.prevent="convert">
        <Notice v-if="blocked" tone="danger">{{ blocked }}</Notice>
        <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>

        <Card v-if="matches.length" data-tour="cocok">
            <CardHeader>
                <h2 class="text-base font-medium">Sudah ada di data karyawan</h2>
                <CardDescription>
                    {{
                        linkOnly
                            ? 'Orang ini masih tercatat bekerja, jadi lamarannya hanya bisa ditautkan.'
                            : 'Orang ini pernah bekerja di sini. Tautkan ke data lamanya, atau buat data baru.'
                    }}
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-3">
                <ul class="divide-y">
                    <li
                        v-for="one in matches"
                        :key="one.id"
                        class="flex flex-wrap items-center justify-between gap-2 py-2"
                    >
                        <span class="flex min-w-0 flex-wrap items-center gap-2 text-sm">
                            <Link
                                :href="employeeRoutes.show(one.id)"
                                class="font-medium break-words underline-offset-4 hover:underline"
                            >
                                {{ one.name }}
                            </Link>
                            <span class="text-muted-foreground">{{ one.number }}</span>
                            <Badge variant="outline">{{ sameAsLabels[one.how] }}</Badge>
                            <Badge v-if="one.former" variant="secondary">Sudah keluar</Badge>
                        </span>
                        <Button
                            type="button"
                            size="sm"
                            :variant="form.employee_id === String(one.id) && !creating ? 'default' : 'outline'"
                            :aria-pressed="form.employee_id === String(one.id) && !creating"
                            :disabled="!can.link"
                            @click="((form.mode = 'link'), (form.employee_id = String(one.id)))"
                        >
                            Tautkan
                        </Button>
                    </li>
                </ul>
                <p v-if="errorOf('employee_id')" class="text-sm text-destructive">{{ errorOf('employee_id') }}</p>
                <RadioGroup v-if="!linkOnly" v-model="form.mode" class="flex flex-col gap-2">
                    <div class="flex items-center gap-2">
                        <RadioGroupItem id="cv-link" value="link" />
                        <Label for="cv-link" class="font-normal">Pakai data lama yang dipilih di atas</Label>
                    </div>
                    <div class="flex items-center gap-2">
                        <RadioGroupItem id="cv-create" value="create" />
                        <Label for="cv-create" class="font-normal">Buat data baru</Label>
                    </div>
                </RadioGroup>
                <div v-if="creating" class="flex flex-col gap-1">
                    <div class="flex items-start gap-2">
                        <Checkbox id="cv-former" v-model="form.confirm_former" />
                        <Label for="cv-former" class="leading-snug font-normal">
                            Data baru tetap dibuat walaupun orang ini pernah bekerja di sini.
                        </Label>
                    </div>
                    <p v-if="errorOf('confirm_former')" class="text-sm text-destructive">
                        {{ errorOf('confirm_former') }}
                    </p>
                </div>
            </CardContent>
        </Card>

        <Card v-if="on_record" data-tour="cocok">
            <CardHeader>
                <h2 class="text-base font-medium">Sudah ada di data karyawan</h2>
                <CardDescription>
                    {{
                        working
                            ? 'Orang ini masih tercatat bekerja. Minta petugas yang berhak melihat data karyawan untuk menautkan lamaran ini.'
                            : 'Orang ini pernah bekerja di sini. Data lamanya hanya terlihat oleh petugas yang berhak melihat data karyawan.'
                    }}
                </CardDescription>
            </CardHeader>
            <CardContent v-if="!working" class="flex flex-col gap-1">
                <div class="flex items-start gap-2">
                    <Checkbox id="cv-former-unseen" v-model="form.confirm_former" />
                    <Label for="cv-former-unseen" class="leading-snug font-normal">
                        Data baru tetap dibuat walaupun orang ini pernah bekerja di sini.
                    </Label>
                </div>
                <p v-if="errorOf('confirm_former')" class="text-sm text-destructive">
                    {{ errorOf('confirm_former') }}
                </p>
            </CardContent>
        </Card>

        <Notice v-if="!allowed && !working" tone="warning">
            {{
                creating
                    ? 'Anda belum berhak menambah data karyawan.'
                    : 'Anda belum berhak melihat data karyawan yang ditautkan.'
            }}
        </Notice>

        <Card data-tour="data">
            <CardHeader>
                <h2 class="text-base font-medium">{{ creating ? 'Data karyawan' : 'Mulai bekerja' }}</h2>
                <CardDescription v-if="!creating">
                    Data karyawan lama tidak ditimpa. Ubah lewat halaman karyawannya.
                </CardDescription>
            </CardHeader>
            <CardContent class="grid gap-5 sm:grid-cols-2">
                <template v-if="creating">
                    <FormField
                        id="cv-number"
                        v-slot="field"
                        label="Nomor karyawan"
                        required
                        :error="errorOf('employee_number')"
                    >
                        <Input
                            id="cv-number"
                            v-model="form.employee_number"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="cv-name" v-slot="field" label="Nama lengkap" required :error="errorOf('full_name')">
                        <Input
                            id="cv-name"
                            v-model="form.full_name"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="cv-email" v-slot="field" label="Email" :error="errorOf('email')">
                        <Input
                            id="cv-email"
                            v-model="form.email"
                            type="email"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="cv-phone" v-slot="field" label="Nomor telepon" :error="errorOf('phone')">
                        <Input
                            id="cv-phone"
                            v-model="form.phone"
                            type="tel"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="cv-birth" v-slot="field" label="Tanggal lahir" :error="errorOf('birth_date')">
                        <DatePicker
                            id="cv-birth"
                            v-model="form.birth_date"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="cv-gender" v-slot="field" label="Jenis kelamin" :error="errorOf('gender')">
                        <OptionSelect
                            id="cv-gender"
                            v-model="form.gender"
                            class="w-full"
                            :options="genders"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="cv-department" v-slot="field" label="Departemen" :error="errorOf('department')">
                        <OptionSelect
                            v-if="departments.length"
                            id="cv-department"
                            v-model="form.department"
                            class="w-full"
                            :options="withEmpty(departments, form.department)"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                        <Input
                            v-else
                            id="cv-department"
                            v-model="form.department"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="cv-position" v-slot="field" label="Jabatan" :error="errorOf('position')">
                        <OptionSelect
                            v-if="positions.length"
                            id="cv-position"
                            v-model="form.position"
                            class="w-full"
                            :options="withEmpty(positions, form.position)"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                        <Input
                            v-else
                            id="cv-position"
                            v-model="form.position"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="cv-type"
                        v-slot="field"
                        label="Jenis hubungan kerja"
                        required
                        :error="errorOf('employment_type')"
                    >
                        <OptionSelect
                            id="cv-type"
                            v-model="form.employment_type"
                            class="w-full"
                            :options="types"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        v-if="needsContractEnd(form.employment_type)"
                        id="cv-end"
                        v-slot="field"
                        label="Akhir kontrak"
                        required
                        :error="errorOf('contract_end')"
                    >
                        <DatePicker
                            id="cv-end"
                            v-model="form.contract_end"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </template>
                <FormField
                    id="cv-start"
                    v-slot="field"
                    label="Tanggal mulai bekerja"
                    required
                    :error="errorOf('hire_date')"
                    :hint="later ? 'Berstatus Belum mulai sampai tanggal ini.' : undefined"
                >
                    <DatePicker
                        id="cv-start"
                        v-model="form.hire_date"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    v-if="creating"
                    id="cv-address"
                    v-slot="field"
                    label="Alamat"
                    :error="errorOf('address')"
                    class="sm:col-span-2"
                >
                    <Textarea
                        id="cv-address"
                        v-model="form.address"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
            </CardContent>
        </Card>

        <Card data-tour="gaji">
            <CardHeader>
                <h2 class="text-base font-medium">Gaji dan berkas</h2>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <FormField
                    id="cv-salary"
                    v-slot="field"
                    label="Gaji pokok per bulan (Rp)"
                    :error="errorOf('salary')"
                    :hint="
                        can.payroll
                            ? 'Kosongkan bila belum diputuskan.'
                            : 'Anda tidak mengelola payroll; angkanya menjadi tugas untuk tim payroll.'
                    "
                >
                    <Input
                        id="cv-salary"
                        v-model="form.salary"
                        inputmode="numeric"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div v-if="can.payroll && form.salary" class="flex items-start gap-2">
                    <Checkbox id="cv-record" v-model="form.record_salary" />
                    <Label for="cv-record" class="leading-snug font-normal">
                        Catat langsung ke payroll, berlaku mulai hari pertama. Tanpa centang ini menjadi tugas.
                    </Label>
                </div>
                <template v-if="creating && can.sensitive">
                    <FormField
                        id="cv-nik"
                        v-slot="field"
                        label="NIK"
                        hint="16 angka, sesuai KTP. Boleh dilengkapi nanti."
                        :error="errorOf('nik')"
                    >
                        <Input
                            id="cv-nik"
                            v-model="form.nik"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </template>
                <div v-if="subject.has_cv && can.sensitive" class="flex items-start gap-2">
                    <Checkbox id="cv-keep" v-model="form.keep_cv" />
                    <Label for="cv-keep" class="leading-snug font-normal">
                        Pindahkan CV ke dokumen karyawan. Tanpa centang ini CV tetap di rekrutmen sampai masa simpan
                        habis, lalu dihapus.
                    </Label>
                </div>
                <div v-if="!offer_accepted && !blocked" class="flex flex-col gap-1">
                    <div class="flex items-start gap-2">
                        <Checkbox id="cv-no-offer" v-model="form.confirm_no_offer" />
                        <Label for="cv-no-offer" class="leading-snug font-normal">
                            Kandidat ini belum punya offer yang diterima. Tetap jadikan karyawan.
                        </Label>
                    </div>
                    <p v-if="errorOf('confirm_no_offer')" class="text-sm text-destructive">
                        {{ errorOf('confirm_no_offer') }}
                    </p>
                </div>
            </CardContent>
        </Card>

        <div class="flex flex-wrap justify-end gap-2" data-tour="simpan">
            <Button as-child variant="outline">
                <Link :href="pipelineRoutes.application(subject.application_id)">Batal</Link>
            </Button>
            <Button type="submit" :disabled="form.processing || !allowed || !!blocked" :aria-busy="form.processing">
                <Spinner v-if="form.processing" />
                Jadikan karyawan
            </Button>
        </div>
    </form>
</template>
