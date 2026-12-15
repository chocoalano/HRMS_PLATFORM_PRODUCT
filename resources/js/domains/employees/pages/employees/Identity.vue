<script setup lang="ts">
import { OptionSelect } from '@/shared/components/ui/select';
import { Link, useForm } from '@inertiajs/vue3';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Textarea } from '@/shared/components/ui/textarea';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { Spinner } from '@/shared/components/ui/spinner';

import { employeeRoutes } from '../../api/routes';
import { identityLabels } from '../../schemas/labels';
import type { Identity } from '../../types';

const props = defineProps<{
    tenant: string;
    employee: { id: number; employee_number: string; full_name: string };
    /** In full: the server records every time this page is opened. */
    identity: Identity;
    ptkp_statuses: string[];
}>();

type Field = keyof Identity;

const fields = Object.keys(identityLabels) as Field[];
const ptkp = [
    { value: '', label: 'Belum diisi' },
    ...props.ptkp_statuses.map((status) => ({ value: status, label: status })),
];
const hints: Partial<Record<Field, string>> = {
    nik: '16 angka, seperti di KTP.',
    npwp: '15 atau 16 angka, tanpa titik dan strip.',
    bank_account: 'Angka saja, tanpa spasi dan strip.',
};

const form = useForm({
    tenant: props.tenant,
    reason: '',
    effective_date: '',
    ...(Object.fromEntries(fields.map((field) => [field, props.identity[field] ?? ''])) as Record<Field, string>),
});

function submit() {
    form.put(employeeRoutes.identity(props.employee.id), { preserveScroll: 'errors' });
}

const guide = {
    id: 'identitas',
    tour: [
        {
            target: 'rahasia',
            title: 'Data rahasia',
            text: 'Disimpan terenkripsi. Ketik angka tanpa spasi, titik, atau strip.',
        },
        { target: 'simpan', title: 'Simpan', text: 'Isian yang dikosongkan akan dihapus.' },
    ],
    steps: [
        'Data di halaman ini rahasia: nama Anda tercatat setiap kali halaman dibuka atau disimpan.',
        'Ketik angka tanpa spasi, titik, atau strip.',
        'Tekan Simpan. Isian yang dikosongkan akan dihapus.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Identitas dan pembayaran"
        :head-title="`Identitas ${employee.full_name}`"
        :description="`${employee.full_name} · ${employee.employee_number}`"
        :back="{ href: employeeRoutes.show(employee.id), label: employee.full_name }"
    />

    <form novalidate class="flex max-w-3xl flex-col gap-6" @submit.prevent="submit">
        <Notice v-if="form.hasErrors" tone="danger" title="Data belum disimpan">
            Perbaiki isian yang ditandai di bawah, lalu simpan lagi.
        </Notice>

        <Card data-tour="rahasia">
            <CardHeader>
                <h2 class="text-base font-medium">Data rahasia</h2>
                <CardDescription>
                    Disimpan terenkripsi. Setiap kali halaman ini dibuka atau disimpan, nama Anda tercatat. Isian yang
                    dikosongkan akan dihapus.
                </CardDescription>
            </CardHeader>
            <CardContent class="grid gap-5 sm:grid-cols-2">
                <FormField
                    v-for="name in fields"
                    :id="name"
                    :key="name"
                    v-slot="field"
                    :label="identityLabels[name]"
                    :hint="hints[name]"
                    :error="form.errors[name]"
                >
                    <OptionSelect
                        v-if="name === 'ptkp_status'"
                        :id="name"
                        v-model="form[name]"
                        class="w-full"
                        :options="ptkp"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                    <Input
                        v-else
                        :id="name"
                        v-model="form[name]"
                        :name="name"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Catatan perubahan</h2>
                <CardDescription>Riwayat karyawan menyebut isian yang berubah, tanpa angkanya.</CardDescription>
            </CardHeader>
            <CardContent class="grid gap-5 sm:grid-cols-2">
                <FormField
                    id="effective_date"
                    v-slot="field"
                    label="Berlaku mulai"
                    hint="Kosongkan bila berlaku hari ini."
                    :error="form.errors.effective_date"
                >
                    <DatePicker
                        id="effective_date"
                        v-model="form.effective_date"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="reason"
                    v-slot="field"
                    label="Alasan perubahan"
                    required
                    :error="form.errors.reason"
                    class="sm:col-span-2"
                >
                    <Textarea
                        id="reason"
                        v-model="form.reason"
                        name="reason"
                        rows="2"
                        aria-required="true"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
            </CardContent>
        </Card>

        <div class="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <Button as-child variant="ghost">
                <Link :href="employeeRoutes.show(employee.id)">Batal</Link>
            </Button>
            <Button data-tour="simpan" type="submit" :disabled="form.processing" :aria-busy="form.processing">
                <Spinner v-if="form.processing" />
                {{ form.processing ? 'Menyimpan…' : 'Simpan' }}
            </Button>
        </div>
    </form>
</template>
