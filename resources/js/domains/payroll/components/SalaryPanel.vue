<script setup lang="ts">
import { SaveIcon } from '@lucide/vue';
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDate } from '@/shared/lib/format';
import { useSalary } from '../composables/usePayroll';
import { rupiah } from '../schemas/labels';
import type { SalaryLine } from '../types';

const props = defineProps<{ tenant: string; salaries: SalaryLine[] }>();

const { form, choose, record } = useSalary(props.tenant);
const people = computed(() =>
    props.salaries.map((line) => ({
        value: String(line.employee_id),
        label: `${line.name} (${line.number})`,
    })),
);
const lineOf = (id: string) => props.salaries.find((line) => String(line.employee_id) === id);

const amounts = [
    {
        field: 'basic',
        label: 'Gaji pokok',
        hint: 'Rupiah sebulan.',
        required: true,
    },
    {
        field: 'fixed_allowance',
        label: 'Tunjangan tetap',
        hint: 'Dibayar sama tiap bulan.',
        required: false,
    },
    {
        field: 'variable_allowance',
        label: 'Tunjangan tidak tetap',
        hint: 'Bergantung kehadiran.',
        required: false,
    },
] as const;
</script>

<template>
    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
        <Card data-tour="isi-gaji">
            <CardHeader>
                <h2 class="text-base font-medium">Catat gaji</h2>
                <CardDescription>
                    Kenaikan atau koreksi dicatat sebagai baris baru; yang lama tidak diubah.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="record">
                    <FormField
                        id="pay-person"
                        v-slot="field"
                        label="Karyawan"
                        :error="form.errors.employee_id"
                        required
                    >
                        <OptionSelect
                            id="pay-person"
                            class="w-full"
                            :model-value="form.employee_id"
                            :options="people"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                            @update:model-value="(id: string) => choose(lineOf(id))"
                        />
                    </FormField>
                    <FormField
                        id="pay-from"
                        v-slot="field"
                        label="Berlaku mulai"
                        :error="form.errors.effective_from"
                        required
                    >
                        <DatePicker
                            id="pay-from"
                            v-model="form.effective_from"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        v-for="amount in amounts"
                        :id="`pay-${amount.field}`"
                        :key="amount.field"
                        v-slot="field"
                        :label="amount.label"
                        :hint="amount.hint"
                        :error="form.errors[amount.field]"
                        :required="amount.required"
                    >
                        <Input
                            :id="`pay-${amount.field}`"
                            v-model="form[amount.field]"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="pay-grade"
                        v-slot="field"
                        label="Golongan"
                        hint="Golongan upah, misalnya III/a. Berbeda dari level jabatan."
                        :error="form.errors.grade"
                    >
                        <Input
                            id="pay-grade"
                            v-model="form.grade"
                            maxlength="20"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="self-start" :disabled="form.processing">
                        <SaveIcon aria-hidden="true" />
                        Catat gaji
                    </Button>
                </form>
            </CardContent>
        </Card>

        <Card data-tour="daftar-gaji">
            <CardHeader>
                <h2 class="text-base font-medium">Gaji karyawan</h2>
                <CardDescription>Yang berlaku hari ini, atau yang paling dekat akan berlaku.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!salaries.length" class="text-sm text-muted-foreground">Belum ada karyawan aktif.</p>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Karyawan</TableHead>
                            <TableHead class="text-right">Pokok</TableHead>
                            <TableHead class="text-right">Tunjangan</TableHead>
                            <TableHead>Berlaku</TableHead>
                            <TableHead><span class="sr-only">Tindakan</span></TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="line in salaries" :key="line.employee_id">
                            <TableCell>
                                {{ line.name }}
                                <span class="block text-xs text-muted-foreground">
                                    {{ line.number }}<template v-if="line.grade"> · {{ line.grade }}</template>
                                </span>
                            </TableCell>
                            <TableCell class="text-right tabular-nums">
                                {{ line.basic === null ? 'Belum diisi' : rupiah(line.basic) }}
                            </TableCell>
                            <TableCell class="text-right tabular-nums">
                                <template v-if="line.basic !== null">
                                    {{ rupiah((line.fixed_allowance ?? 0) + (line.variable_allowance ?? 0)) }}
                                </template>
                            </TableCell>
                            <TableCell>{{ line.effective_from ? formatDate(line.effective_from) : '' }}</TableCell>
                            <TableCell class="text-right">
                                <Button
                                    size="sm"
                                    variant="outline"
                                    :aria-label="`Catat gaji ${line.name}`"
                                    @click="choose(line)"
                                >
                                    {{ line.basic === null ? 'Isi' : 'Ubah' }}
                                </Button>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>
</template>
