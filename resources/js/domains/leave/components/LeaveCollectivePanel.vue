<script setup lang="ts">
import { CalendarDaysIcon, PlusIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PeoplePicker from '@/shared/components/layout/PeoplePicker.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { formatDate } from '@/shared/lib/format';
import { useCollectiveDays } from '../composables/useCollectiveDays';
import type { CollectiveDay, LeavePerson, LeaveType } from '../types';

const props = defineProps<{ tenant: string; days: CollectiveDay[]; types: LeaveType[]; people: LeavePerson[] }>();

const { form, declare, removal, withdrawing, withdraw } = useCollectiveDays(props.tenant);
const refused = computed(() => (removal.errors as Record<string, string | undefined>).request);
const options = computed(() => [
    { value: '', label: 'Tidak memotong saldo' },
    ...props.types.filter((kind) => kind.has_balance).map((kind) => ({ value: String(kind.id), label: kind.name })),
]);

function about(day: CollectiveDay): string {
    const kind = props.types.find((one) => one.id === day.leave_type_id);

    return [
        kind ? `memotong ${kind.name}` : 'tidak memotong saldo',
        day.working ? `${day.working} orang tetap masuk` : null,
    ]
        .filter((part) => part !== null)
        .join(' · ');
}
</script>

<template>
    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Tetapkan cuti bersama</h2>
                <CardDescription>
                    Berlaku untuk semua karyawan aktif. Bukan hari libur resmi, jadi upah lembur tidak berubah.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="declare">
                    <FormField id="collective-day" v-slot="field" label="Tanggal" :error="form.errors.day" required>
                        <DatePicker
                            id="collective-day"
                            v-model="form.day"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="collective-name" v-slot="field" label="Nama" :error="form.errors.name" required>
                        <Input
                            id="collective-name"
                            v-model="form.name"
                            maxlength="100"
                            autocomplete="off"
                            placeholder="Misalnya Cuti bersama Idul Fitri"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="collective-type"
                        v-slot="field"
                        label="Dipotong dari"
                        hint="Karyawan yang berhak dipotong satu hari, walau saldonya jadi minus."
                        :error="form.errors.leave_type_id"
                    >
                        <OptionSelect
                            id="collective-type"
                            v-model="form.leave_type_id"
                            class="w-full"
                            :options="options"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="collective-working"
                        label="Tetap masuk"
                        hint="Yang dipilih tidak diliburkan dan saldonya tidak dipotong."
                        :error="form.errors.working_ids"
                    >
                        <PeoplePicker id="collective-working" v-model="form.working_ids" :people="people" />
                    </FormField>
                    <Button type="submit" class="self-start" :disabled="form.processing">
                        <PlusIcon aria-hidden="true" />
                        Tetapkan
                    </Button>
                </form>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Cuti bersama</h2>
                <CardDescription>Dari sebulan ke belakang sampai setahun ke depan.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="refused" role="alert" class="mb-3 text-sm text-destructive">{{ refused }}</p>
                <Empty v-if="!days.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><CalendarDaysIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada cuti bersama</EmptyTitle>
                        <EmptyDescription>Tetapkan tanggalnya di formulir sebelah.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <ul v-else class="divide-y">
                    <li
                        v-for="one in days"
                        :key="one.id"
                        class="flex flex-wrap items-center justify-between gap-2 py-3"
                    >
                        <div class="min-w-0">
                            <p class="font-medium break-words">{{ one.name }}</p>
                            <p class="text-sm text-muted-foreground">{{ formatDate(one.day) }} · {{ about(one) }}</p>
                        </div>
                        <ConfirmDialog
                            :open="withdrawing === one.id"
                            title="Batalkan cuti bersama ini?"
                            description="Saldo yang dipotong dikembalikan, dan hari itu kembali menjadi hari kerja."
                            confirm-label="Batalkan cuti bersama"
                            :processing="removal.processing"
                            destructive
                            @update:open="withdrawing = $event ? one.id : null"
                            @confirm="withdraw(one.id)"
                        >
                            <template #trigger>
                                <Button size="sm" variant="outline">Batalkan</Button>
                            </template>
                        </ConfirmDialog>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
