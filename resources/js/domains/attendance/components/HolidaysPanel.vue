<script setup lang="ts">
import { CalendarOffIcon, PlusIcon, Trash2Icon } from '@lucide/vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { formatDate } from '@/shared/lib/format';
import { useHolidays } from '../composables/useHolidays';
import type { Holiday } from '../types';

const props = defineProps<{ tenant: string; weekDays: number; holidays: Holiday[] }>();

const { form, add, removal, removing, remove, week, saveWeek } = useHolidays(props.tenant);
const weeks = [
    { value: '5', label: '5 hari kerja (Senin–Jumat)' },
    { value: '6', label: '6 hari kerja (Senin–Sabtu)' },
];
</script>

<template>
    <div class="flex max-w-3xl flex-col gap-6">
        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Pola hari kerja</h2>
                <CardDescription>
                    Dipakai untuk hari yang tidak ada di roster. Roster tetap diutamakan.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-2">
                <Notice v-if="week.errors.week_days" tone="danger">{{ week.errors.week_days }}</Notice>
                <FormField id="work-week" label="Hari kerja seminggu">
                    <OptionSelect
                        id="work-week"
                        class="w-full sm:w-72"
                        :model-value="String(weekDays)"
                        :options="weeks"
                        :disabled="week.processing"
                        @update:model-value="saveWeek"
                    />
                </FormField>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Hari libur resmi</h2>
                <CardDescription>
                    Tanggal di sini tidak memotong saldo cuti, dan lembur di hari itu dihitung sebagai lembur hari
                    libur.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <form novalidate class="grid items-start gap-4 sm:grid-cols-[1fr_2fr_auto]" @submit.prevent="add">
                    <FormField id="holiday-day" v-slot="field" label="Tanggal" :error="form.errors.day" required>
                        <DatePicker
                            id="holiday-day"
                            v-model="form.day"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="holiday-name" v-slot="field" label="Nama" :error="form.errors.name" required>
                        <Input
                            id="holiday-name"
                            v-model="form.name"
                            autocomplete="off"
                            placeholder="Misalnya Hari Natal"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="sm:mt-6" :disabled="form.processing">
                        <PlusIcon aria-hidden="true" />
                        Tambah
                    </Button>
                </form>

                <Empty v-if="!holidays.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><CalendarOffIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada hari libur</EmptyTitle>
                        <EmptyDescription>
                            Masukkan hari libur nasional dan cuti bersama yang diliburkan perusahaan.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <ul v-else class="divide-y">
                    <li v-for="one in holidays" :key="one.id" class="flex items-center justify-between gap-2 py-2">
                        <div class="min-w-0">
                            <p class="font-medium break-words">{{ one.name }}</p>
                            <p class="text-sm text-muted-foreground">{{ formatDate(one.day) }}</p>
                        </div>
                        <ConfirmDialog
                            :open="removing === one.id"
                            title="Hapus hari libur ini?"
                            description="Tanggal itu kembali dihitung sebagai hari biasa."
                            confirm-label="Hapus"
                            :processing="removal.processing"
                            destructive
                            @update:open="removing = $event ? one.id : null"
                            @confirm="remove(one.id)"
                        >
                            <template #trigger>
                                <Button size="icon-sm" variant="ghost" :aria-label="`Hapus ${one.name}`">
                                    <Trash2Icon aria-hidden="true" />
                                </Button>
                            </template>
                        </ConfirmDialog>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
