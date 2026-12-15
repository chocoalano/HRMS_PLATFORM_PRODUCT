<script setup lang="ts">
import { CopyIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PeoplePicker from '@/shared/components/layout/PeoplePicker.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { addDays } from '@/shared/lib/format';
import { useRoster } from '../composables/useRoster';
import type { PersonChoice, Shift } from '../types';

const props = defineProps<{ tenant: string; week: string; people: PersonChoice[]; shifts: Shift[] }>();

const { form, toggleDay, fill, copy, copyLastWeek } = useRoster(props.tenant, props.week, addDays(props.week, 6));

const days = ['Sen', 'Sel', 'Rab', 'Kam', 'Jum', 'Sab', 'Min'];
const shiftOptions = computed(() => [
    { value: '', label: 'Pilih shift' },
    ...props.shifts.map((one) => ({ value: one.id.toString(), label: `${one.name} (${one.starts}–${one.ends})` })),
    { value: 'off', label: 'Libur' },
]);
const copyRefused = computed(() => Object.values(copy.errors)[0]);
</script>

<template>
    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">Isi jadwal</h2>
            <p class="text-sm text-muted-foreground">
                Pilih orang, rentang tanggal, hari, lalu shift atau libur. Jadwal yang sudah ada pada hari itu diganti;
                yang bentrok ditolak seluruhnya.
            </p>
        </CardHeader>
        <CardContent>
            <form novalidate class="grid gap-4 lg:grid-cols-2" @submit.prevent="fill">
                <FormField id="roster-people" label="Karyawan" :error="form.errors.employee_ids" required>
                    <PeoplePicker id="roster-people" v-model="form.employee_ids" :people="people" />
                </FormField>
                <div class="flex flex-col gap-4">
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField id="roster-from" v-slot="field" label="Dari" :error="form.errors.from" required>
                            <DatePicker
                                id="roster-from"
                                v-model="form.from"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField id="roster-to" v-slot="field" label="Sampai" :error="form.errors.to" required>
                            <DatePicker
                                id="roster-to"
                                v-model="form.to"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <div role="group" aria-labelledby="roster-days" class="flex flex-col gap-2">
                        <p id="roster-days" class="text-sm font-medium">Hari</p>
                        <div class="flex flex-wrap gap-3">
                            <div v-for="(label, index) in days" :key="label" class="flex items-center gap-2">
                                <Checkbox
                                    :id="`roster-day-${index + 1}`"
                                    :model-value="form.weekdays.includes(index + 1)"
                                    @update:model-value="toggleDay(index + 1, $event)"
                                />
                                <Label :for="`roster-day-${index + 1}`" class="font-normal">{{ label }}</Label>
                            </div>
                        </div>
                        <p v-if="form.errors.weekdays" class="text-sm text-destructive">{{ form.errors.weekdays }}</p>
                    </div>
                    <FormField id="roster-shift" v-slot="field" label="Shift" :error="form.errors.shift" required>
                        <OptionSelect
                            id="roster-shift"
                            v-model="form.shift"
                            class="w-full"
                            :options="shiftOptions"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div v-if="form.shift && form.shift !== 'off'" class="flex items-start gap-2">
                        <Checkbox
                            id="roster-split"
                            :model-value="form.split"
                            @update:model-value="form.split = $event === true"
                        />
                        <Label for="roster-split" class="flex flex-col items-start gap-1 font-normal">
                            Tambahkan sebagai shift kedua (split shift)
                            <span class="text-muted-foreground">Tanpa centang, jadwal hari itu diganti.</span>
                        </Label>
                    </div>
                    <Notice v-if="copyRefused" tone="danger">{{ copyRefused }}</Notice>
                    <div class="flex flex-wrap gap-2">
                        <Button type="submit" :disabled="form.processing">
                            {{ form.processing ? 'Menyimpan…' : 'Simpan jadwal' }}
                        </Button>
                        <Button
                            type="button"
                            variant="outline"
                            :disabled="copy.processing"
                            @click="copyLastWeek(people.map((person) => person.id))"
                        >
                            <CopyIcon aria-hidden="true" />
                            Salin minggu sebelumnya
                        </Button>
                    </div>
                </div>
            </form>
        </CardContent>
    </Card>
</template>
