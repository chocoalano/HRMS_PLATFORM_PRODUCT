<script setup lang="ts">
import { Link, useForm } from '@inertiajs/vue3';
import { CircleAlertIcon } from '@lucide/vue';
import { nextTick } from 'vue';

import FormField from '@/components/FormField.vue';
import PageHeader from '@/components/PageHeader.vue';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';
import type { Choice, Employee, EmployeeStatus, Gender } from '@/types';

const props = defineProps<{
    tenant: string;
    /** `null` on the page that adds an employee. */
    employee: Employee | null;
    statuses: Choice<EmployeeStatus>[];
    genders: Choice<Gender>[];
}>();

const employee = props.employee;

const form = useForm({
    tenant: props.tenant,
    employee_number: employee?.employee_number ?? '',
    full_name: employee?.full_name ?? '',
    email: employee?.email ?? '',
    phone: employee?.phone ?? '',
    birth_date: employee?.birth_date ?? '',
    gender: (employee?.gender ?? '') as Gender | '',
    department: employee?.department ?? '',
    position: employee?.position ?? '',
    hire_date: employee?.hire_date ?? '',
    status: employee?.status ?? ('active' as EmployeeStatus),
    address: employee?.address ?? '',
});

/** The fields in the order the page shows them, to put the cursor on the first one that is wrong. */
const order = [
    'employee_number',
    'full_name',
    'email',
    'phone',
    'birth_date',
    'gender',
    'address',
    'department',
    'position',
    'hire_date',
    'status',
] as const;

function focusFirstError() {
    const field = order.find((name) => form.errors[name]);
    if (!field) {
        return;
    }
    void nextTick(() => {
        const control =
            document.querySelector<HTMLElement>(`[name="${field}"]:checked`) ??
            document.querySelector<HTMLElement>(`[name="${field}"]`);
        control?.focus();
    });
}

function submit() {
    const options = { preserveScroll: 'errors' as const, onError: focusFirstError };
    if (employee) {
        form.put(`/employees/${employee.id}`, options);
    } else {
        form.post('/employees', options);
    }
}
</script>

<template>
    <PageHeader
        :title="employee ? `Ubah ${employee.full_name}` : 'Tambah karyawan'"
        description="Nomor karyawan, nama lengkap, dan status wajib diisi. Kolom lain boleh kosong."
        :back="
            employee
                ? { href: `/employees/${employee.id}`, label: employee.full_name }
                : { href: '/employees', label: 'Karyawan' }
        "
    />

    <form novalidate class="flex max-w-3xl flex-col gap-6" @submit.prevent="submit">
        <Alert v-if="form.hasErrors" variant="destructive">
            <CircleAlertIcon aria-hidden="true" />
            <AlertTitle>Data belum disimpan</AlertTitle>
            <AlertDescription>Perbaiki isian yang ditandai di bawah, lalu simpan lagi.</AlertDescription>
        </Alert>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Identitas</h2>
                <CardDescription>Nomor karyawan harus unik di organisasi ini.</CardDescription>
            </CardHeader>
            <CardContent class="grid gap-5 sm:grid-cols-2">
                <FormField
                    id="employee_number"
                    v-slot="field"
                    label="Nomor karyawan"
                    required
                    :error="form.errors.employee_number"
                >
                    <Input
                        id="employee_number"
                        v-model="form.employee_number"
                        name="employee_number"
                        autocomplete="off"
                        aria-required="true"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="full_name" v-slot="field" label="Nama lengkap" required :error="form.errors.full_name">
                    <Input
                        id="full_name"
                        v-model="form.full_name"
                        name="full_name"
                        autocomplete="off"
                        aria-required="true"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="email"
                    v-slot="field"
                    label="Email"
                    hint="Bila sama dengan email akun di organisasi ini, karyawan ditautkan ke akun itu secara otomatis."
                    :error="form.errors.email"
                >
                    <Input
                        id="email"
                        v-model="form.email"
                        name="email"
                        type="email"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="phone" v-slot="field" label="Telepon" :error="form.errors.phone">
                    <Input
                        id="phone"
                        v-model="form.phone"
                        name="phone"
                        type="tel"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="birth_date" v-slot="field" label="Tanggal lahir" :error="form.errors.birth_date">
                    <Input
                        id="birth_date"
                        v-model="form.birth_date"
                        name="birth_date"
                        type="date"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <fieldset
                    class="flex flex-col gap-2"
                    :aria-describedby="form.errors.gender ? 'gender-error' : undefined"
                >
                    <legend class="mb-2 text-sm leading-none font-medium">Jenis kelamin</legend>
                    <div class="flex min-h-9 flex-wrap items-center gap-x-5 gap-y-2">
                        <label v-for="choice in genders" :key="choice.value" class="flex items-center gap-2 text-sm">
                            <input
                                v-model="form.gender"
                                type="radio"
                                name="gender"
                                :value="choice.value"
                                class="size-4 accent-primary"
                                :aria-invalid="form.errors.gender ? true : undefined"
                            />
                            {{ choice.label }}
                        </label>
                        <label class="flex items-center gap-2 text-sm text-muted-foreground">
                            <input
                                v-model="form.gender"
                                type="radio"
                                name="gender"
                                value=""
                                class="size-4 accent-primary"
                            />
                            Tidak diisi
                        </label>
                    </div>
                    <p v-if="form.errors.gender" id="gender-error" class="text-sm text-destructive">
                        {{ form.errors.gender }}
                    </p>
                </fieldset>
                <FormField
                    id="address"
                    v-slot="field"
                    label="Alamat"
                    :error="form.errors.address"
                    class="sm:col-span-2"
                >
                    <Textarea
                        id="address"
                        v-model="form.address"
                        name="address"
                        rows="3"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Pekerjaan</h2>
            </CardHeader>
            <CardContent class="grid gap-5 sm:grid-cols-2">
                <FormField id="department" v-slot="field" label="Departemen" :error="form.errors.department">
                    <Input
                        id="department"
                        v-model="form.department"
                        name="department"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="position" v-slot="field" label="Jabatan" :error="form.errors.position">
                    <Input
                        id="position"
                        v-model="form.position"
                        name="position"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="hire_date" v-slot="field" label="Tanggal masuk" :error="form.errors.hire_date">
                    <Input
                        id="hire_date"
                        v-model="form.hire_date"
                        name="hire_date"
                        type="date"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <fieldset
                    class="flex flex-col gap-2"
                    :aria-describedby="form.errors.status ? 'status-error' : undefined"
                >
                    <legend class="mb-2 flex items-center gap-2 text-sm leading-none font-medium">
                        Status
                        <span class="text-muted-foreground">(wajib)</span>
                    </legend>
                    <div class="flex min-h-9 flex-wrap items-center gap-x-5 gap-y-2">
                        <label v-for="choice in statuses" :key="choice.value" class="flex items-center gap-2 text-sm">
                            <input
                                v-model="form.status"
                                type="radio"
                                name="status"
                                :value="choice.value"
                                class="size-4 accent-primary"
                                :aria-invalid="form.errors.status ? true : undefined"
                            />
                            {{ choice.label }}
                        </label>
                    </div>
                    <p v-if="form.errors.status" id="status-error" class="text-sm text-destructive">
                        {{ form.errors.status }}
                    </p>
                </fieldset>
            </CardContent>
        </Card>

        <div class="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
            <Button as-child variant="ghost">
                <Link :href="employee ? `/employees/${employee.id}` : '/employees'">Batal</Link>
            </Button>
            <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                {{ form.processing ? 'Menyimpan…' : employee ? 'Simpan perubahan' : 'Tambah karyawan' }}
            </Button>
        </div>
    </form>
</template>
