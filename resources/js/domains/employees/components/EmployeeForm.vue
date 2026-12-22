<script setup lang="ts">
import { DatePicker } from '@/shared/components/ui/date-picker';
import { OptionSelect } from '@/shared/components/ui/select';
import { Label } from '@/shared/components/ui/label';
import { Link, useForm } from '@inertiajs/vue3';
import { computed, nextTick } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { RadioGroup, RadioGroupItem } from '@/shared/components/ui/radio-group';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import type { Choice } from '@/shared/types';
import { employeeRoutes } from '../api/routes';
import { employeeFormValues, firstInvalidField, genderValue, NO_GENDER } from '../schemas/employee-form';
import { employmentTypeLabels, endingTypes } from '../schemas/labels';
import type { Employee, EmployeeStatus, EmploymentType, Gender, StructureNames } from '../types';

const props = defineProps<{
    tenant: string;
    /** `null` on the page that adds an employee. */
    employee: Employee | null;
    statuses: Choice<EmployeeStatus>[];
    genders: Choice<Gender>[];
    structure: StructureNames;
}>();

const employee = props.employee;
const form = useForm(employeeFormValues(props.tenant, employee));

const types = [
    { value: '', label: 'Belum ditentukan' },
    ...Object.entries(employmentTypeLabels).map(([value, label]) => ({ value, label })),
];
const ends = computed(() => endingTypes.includes(form.employment_type as EmploymentType));

// Once the company keeps a structure, a filled name and leaving move only by an approved work change.
const kept = computed(() => props.structure.departments.length + props.structure.positions.length > 0);
const locked = (field: 'department' | 'position') => kept.value && Boolean(employee?.[field]);
const lockedHint = 'Diubah lewat perubahan kerja di halaman karyawan.';

const hasLeft = (status: EmployeeStatus) => status === 'terminated' || status === 'resigned';
const exitsLocked = computed(() => kept.value && employee !== null && !hasLeft(employee.status));
// Only a new record, or one still waiting, may wait for its first day.
const mayWait = employee === null || employee.status === 'incoming';
const statusChoices = computed(() =>
    props.statuses.filter(
        (choice) => !(exitsLocked.value && hasLeft(choice.value)) && (mayWait || choice.value !== 'incoming'),
    ),
);

/** The kept names, with the record's own even when it is no longer one of them. */
function nameOptions(names: string[], current: string | null | undefined) {
    const listed = current && !names.includes(current) ? [current, ...names] : names;

    return [{ value: '', label: 'Belum ditentukan' }, ...listed.map((name) => ({ value: name, label: name }))];
}

/** Puts the cursor on the first field that is wrong. */
function focusFirstError() {
    const field = firstInvalidField(form.errors);
    if (!field) {
        return;
    }
    void nextTick(() => {
        // A group of choices is named by `data-field`: its chosen one takes the cursor.
        const control =
            document.querySelector<HTMLElement>(`[data-field="${field}"] [role="radio"][aria-checked="true"]`) ??
            document.querySelector<HTMLElement>(`[data-field="${field}"] [role="radio"]`) ??
            document.querySelector<HTMLElement>(`[name="${field}"]`);
        control?.focus();
    });
}

function chooseGender(value: unknown) {
    form.gender = genderValue(value);
}

function chooseStatus(value: unknown) {
    form.status = value as EmployeeStatus;
}

function submit() {
    const options = { preserveScroll: 'errors' as const, onError: focusFirstError };
    if (employee) {
        form.put(employeeRoutes.show(employee.id), options);
    } else {
        form.post(employeeRoutes.list, options);
    }
}
</script>

<template>
    <form novalidate class="flex max-w-3xl flex-col gap-6" @submit.prevent="submit">
        <Notice v-if="form.hasErrors" tone="danger" title="Data belum disimpan">
            Perbaiki isian yang ditandai di bawah, lalu simpan lagi.
        </Notice>

        <Card data-tour="identitas">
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
                    :hint="
                        employee?.user_id
                            ? 'Mengganti email di sini tidak mengubah email yang dipakai karyawan untuk masuk.'
                            : 'Undangan akses dikirim ke email ini. Bila sama dengan email akun di organisasi ini, karyawan ditautkan secara otomatis.'
                    "
                    required
                    :error="form.errors.email"
                >
                    <Input
                        id="email"
                        v-model="form.email"
                        name="email"
                        type="email"
                        autocomplete="off"
                        aria-required="true"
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
                    <DatePicker
                        id="birth_date"
                        v-model="form.birth_date"
                        name="birth_date"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="flex flex-col gap-2">
                    <p id="gender-label" class="mb-2 text-sm leading-none font-medium">Jenis kelamin</p>
                    <RadioGroup
                        data-field="gender"
                        aria-labelledby="gender-label"
                        :aria-describedby="form.errors.gender ? 'gender-error' : undefined"
                        class="flex min-h-9 flex-wrap items-center gap-x-5 gap-y-2"
                        :model-value="form.gender || NO_GENDER"
                        @update:model-value="chooseGender"
                    >
                        <Label
                            v-for="choice in genders"
                            :key="choice.value"
                            class="flex items-center gap-2 font-normal"
                        >
                            <RadioGroupItem
                                :value="choice.value"
                                :aria-invalid="form.errors.gender ? true : undefined"
                            />
                            {{ choice.label }}
                        </Label>
                        <Label class="flex items-center gap-2 font-normal text-muted-foreground">
                            <RadioGroupItem :value="NO_GENDER" />
                            Tidak diisi
                        </Label>
                    </RadioGroup>
                    <p v-if="form.errors.gender" id="gender-error" class="text-sm text-destructive">
                        {{ form.errors.gender }}
                    </p>
                </div>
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

        <Card data-tour="pekerjaan">
            <CardHeader>
                <h2 class="text-base font-medium">Pekerjaan</h2>
            </CardHeader>
            <CardContent class="grid gap-5 sm:grid-cols-2">
                <FormField
                    id="department"
                    v-slot="field"
                    label="Departemen"
                    :hint="locked('department') ? lockedHint : undefined"
                    :error="form.errors.department"
                >
                    <OptionSelect
                        v-if="structure.departments.length"
                        id="department"
                        v-model="form.department"
                        class="w-full"
                        :options="nameOptions(structure.departments, employee?.department)"
                        :disabled="locked('department')"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                    <Input
                        v-else
                        id="department"
                        v-model="form.department"
                        name="department"
                        autocomplete="off"
                        :disabled="locked('department')"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="position"
                    v-slot="field"
                    label="Jabatan"
                    :hint="locked('position') ? lockedHint : undefined"
                    :error="form.errors.position"
                >
                    <OptionSelect
                        v-if="structure.positions.length"
                        id="position"
                        v-model="form.position"
                        class="w-full"
                        :options="nameOptions(structure.positions, employee?.position)"
                        :disabled="locked('position')"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                    <Input
                        v-else
                        id="position"
                        v-model="form.position"
                        name="position"
                        autocomplete="off"
                        :disabled="locked('position')"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="hire_date" v-slot="field" label="Tanggal masuk" :error="form.errors.hire_date">
                    <DatePicker
                        id="hire_date"
                        v-model="form.hire_date"
                        name="hire_date"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="flex flex-col gap-2">
                    <p id="status-label" class="mb-2 flex items-center gap-2 text-sm leading-none font-medium">
                        Status
                        <span class="text-muted-foreground">(wajib)</span>
                    </p>
                    <RadioGroup
                        data-field="status"
                        aria-labelledby="status-label"
                        :aria-describedby="form.errors.status ? 'status-error' : undefined"
                        aria-required="true"
                        class="flex min-h-9 flex-wrap items-center gap-x-5 gap-y-2"
                        :model-value="form.status"
                        @update:model-value="chooseStatus"
                    >
                        <Label
                            v-for="choice in statusChoices"
                            :key="choice.value"
                            class="flex items-center gap-2 font-normal"
                        >
                            <RadioGroupItem
                                :value="choice.value"
                                :aria-invalid="form.errors.status ? true : undefined"
                            />
                            {{ choice.label }}
                        </Label>
                    </RadioGroup>
                    <p v-if="exitsLocked" class="text-sm text-muted-foreground">
                        Berhenti atau mengundurkan diri dicatat lewat perubahan kerja di halaman karyawan.
                    </p>
                    <p v-if="form.errors.status" id="status-error" class="text-sm text-destructive">
                        {{ form.errors.status }}
                    </p>
                </div>
                <template v-if="!employee">
                    <FormField
                        id="employment_type"
                        v-slot="field"
                        label="Jenis hubungan kerja"
                        :error="form.errors.employment_type"
                    >
                        <OptionSelect
                            id="employment_type"
                            v-model="form.employment_type"
                            class="w-full"
                            :options="types"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        v-if="ends"
                        id="contract_end"
                        v-slot="field"
                        label="Akhir kontrak"
                        required
                        :error="form.errors.contract_end"
                    >
                        <DatePicker
                            id="contract_end"
                            v-model="form.contract_end"
                            name="contract_end"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </template>
            </CardContent>
        </Card>

        <Card v-if="employee">
            <CardHeader>
                <h2 class="text-base font-medium">Catatan perubahan</h2>
                <CardDescription>
                    Setiap perubahan disimpan di riwayat karyawan beserta alasannya. Perubahan yang baru berlaku nanti
                    dicatat di bagian Hubungan kerja.
                </CardDescription>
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
                        name="effective_date"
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
                <Link :href="employee ? employeeRoutes.show(employee.id) : employeeRoutes.list">Batal</Link>
            </Button>
            <Button data-tour="simpan" type="submit" :disabled="form.processing" :aria-busy="form.processing">
                <Spinner v-if="form.processing" />
                {{ form.processing ? 'Menyimpan…' : employee ? 'Simpan perubahan' : 'Tambah karyawan' }}
            </Button>
        </div>
    </form>
</template>
