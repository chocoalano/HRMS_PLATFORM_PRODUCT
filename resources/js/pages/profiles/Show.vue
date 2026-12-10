<script setup lang="ts">
import { useForm, usePage } from '@inertiajs/vue3';
import { UserRoundXIcon } from '@lucide/vue';
import { computed } from 'vue';

import FormField from '@/components/FormField.vue';
import PageHeader from '@/components/PageHeader.vue';
import StatusBadge from '@/components/StatusBadge.vue';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Textarea } from '@/components/ui/textarea';
import { genderLabels } from '@/lib/labels';
import { formatDate } from '@/lib/utils';
import type { Employee } from '@/types';

/** The person's own record: no ids, nothing internal. */
type Profile = Omit<Employee, 'id' | 'user_id' | 'created_at' | 'updated_at'>;

const props = defineProps<{
    tenant: string;
    /** `null` while the account is not linked to an employee of this organisation. */
    employee: Profile | null;
    can_update: boolean;
}>();

const page = usePage();
const tenantName = computed(() => page.props.auth.tenant?.name ?? 'organisasi ini');

const details = computed(() => {
    const employee = props.employee;
    if (!employee) {
        return [];
    }
    const rows = [
        { label: 'Nomor karyawan', value: employee.employee_number },
        { label: 'Nama lengkap', value: employee.full_name },
        { label: 'Email', value: employee.email },
        { label: 'Tanggal lahir', value: employee.birth_date && formatDate(employee.birth_date) },
        { label: 'Jenis kelamin', value: employee.gender && genderLabels[employee.gender] },
        { label: 'Departemen', value: employee.department },
        { label: 'Jabatan', value: employee.position },
        { label: 'Tanggal masuk', value: employee.hire_date && formatDate(employee.hire_date) },
    ];
    // Someone who may change phone and address finds them in the form instead.
    if (!props.can_update) {
        rows.push({ label: 'Telepon', value: employee.phone }, { label: 'Alamat', value: employee.address });
    }

    return rows;
});

const form = useForm({
    tenant: props.tenant,
    phone: props.employee?.phone ?? '',
    address: props.employee?.address ?? '',
});

function submit() {
    form.put('/profile', { preserveScroll: true });
}
</script>

<template>
    <PageHeader title="Profil saya" :description="`Data karyawan Anda di ${tenantName}.`" />

    <Card v-if="!employee" class="max-w-2xl">
        <CardContent class="flex flex-col items-start gap-3 sm:flex-row">
            <UserRoundXIcon aria-hidden="true" class="size-6 shrink-0 text-muted-foreground" />
            <div class="flex flex-col gap-1">
                <h2 class="font-medium">Akun Anda belum tertaut ke data karyawan</h2>
                <p class="text-sm text-muted-foreground">
                    Minta bagian HR di {{ tenantName }} menautkan akun
                    <span class="font-medium text-foreground">{{ page.props.auth.user?.email }}</span>
                    ke data karyawan Anda. Setelah itu, data Anda tampil di sini.
                </p>
            </div>
        </CardContent>
    </Card>

    <div v-else class="grid items-start gap-6 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <Card>
            <CardHeader class="flex flex-wrap items-start justify-between gap-2">
                <div class="flex flex-col gap-1">
                    <h2 class="text-base font-medium">Data karyawan</h2>
                    <CardDescription>Hanya bagian HR yang dapat mengubah data ini.</CardDescription>
                </div>
                <StatusBadge :status="employee.status" />
            </CardHeader>
            <CardContent>
                <dl class="grid gap-x-8 gap-y-5 sm:grid-cols-2">
                    <div v-for="detail in details" :key="detail.label" class="flex flex-col gap-1">
                        <dt class="text-sm text-muted-foreground">{{ detail.label }}</dt>
                        <dd class="break-words whitespace-pre-line">
                            <template v-if="detail.value">{{ detail.value }}</template>
                            <span v-else class="text-muted-foreground">Belum diisi</span>
                        </dd>
                    </div>
                </dl>
            </CardContent>
        </Card>

        <Card v-if="can_update">
            <CardHeader>
                <h2 class="text-base font-medium">Kontak</h2>
                <CardDescription>Perbarui telepon dan alamat Anda bila berubah.</CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-5" @submit.prevent="submit">
                    <FormField id="phone" v-slot="field" label="Telepon" :error="form.errors.phone">
                        <Input
                            id="phone"
                            v-model="form.phone"
                            name="phone"
                            type="tel"
                            autocomplete="tel"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="address" v-slot="field" label="Alamat" :error="form.errors.address">
                        <Textarea
                            id="address"
                            v-model="form.address"
                            name="address"
                            rows="4"
                            autocomplete="street-address"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="w-fit" :disabled="form.processing" :aria-busy="form.processing">
                        {{ form.processing ? 'Menyimpan…' : 'Simpan perubahan' }}
                    </Button>
                </form>
            </CardContent>
        </Card>
    </div>
</template>
