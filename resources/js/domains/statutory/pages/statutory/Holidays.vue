<script setup lang="ts">
import { GiftIcon, PlusIcon, Trash2Icon } from '@lucide/vue';
import { computed, ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDate } from '@/shared/lib/format';
import { useHoliday } from '../../composables/useStatutory';
import { monthOptions, spokenMonth, statutoryDisclaimer } from '../../schemas/labels';
import type { Holiday } from '../../types';

const props = defineProps<{
    tenant: string;
    month: string;
    holidays: Holiday[];
}>();

const guide = {
    id: 'statutory-holidays',
    tour: [
        {
            target: 'tambah-hari-raya',
            title: 'Hari raya',
            text: 'Nama, tanggal hari raya, dan periode gaji tempat THR dibayar.',
        },
        {
            target: 'daftar-hari-raya',
            title: 'Yang sudah dicatat',
            text: 'Hapus yang salah sebelum periodenya dikunci. Periode yang sudah dikunci tidak berubah.',
        },
    ],
    steps: [
        'Catat hari raya keagamaan dan periode gaji tempat THR dibayar.',
        'Susun pratinjau periodenya. Tiap karyawan mendapat baris THR menurut masa kerjanya pada tanggal hari raya.',
        'THR masuk penghasilan bruto bulan itu untuk PPh 21.',
        'Aturan THR: masa kerja 12 bulan atau lebih mendapat satu bulan upah, 1 sampai kurang dari 12 bulan secara proporsional.',
        'Aplikasi ini tidak memilah karyawan menurut agama; catat hanya hari raya yang berlaku bagi semua yang dibayar.',
    ],
};

const holiday = useHoliday(props.tenant, props.month);
const months = computed(() => monthOptions(props.month));
const removing = ref<Holiday | null>(null);

function confirmRemoval() {
    if (removing.value) {
        holiday.remove(removing.value, () => (removing.value = null));
    }
}
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Hari raya dan THR"
        description="Hari raya yang dibayarkan THR-nya, dan periode gaji tempat dibayar."
    />

    <div class="flex flex-col gap-6">
        <Notice tone="info" title="Perhatikan">{{ statutoryDisclaimer }}</Notice>

        <Card data-tour="tambah-hari-raya" class="max-w-xl">
            <CardHeader>
                <h2 class="text-base font-medium">Tambah hari raya</h2>
                <CardDescription>Berlaku bila perhitungan BPJS, PPh 21, dan THR dinyalakan.</CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="holiday.add">
                    <FormField id="thr-name" v-slot="field" label="Nama" :error="holiday.form.errors.name" required>
                        <Input
                            id="thr-name"
                            v-model="holiday.form.name"
                            maxlength="80"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="thr-date"
                        v-slot="field"
                        label="Tanggal hari raya"
                        hint="Masa kerja dihitung sampai tanggal ini."
                        :error="holiday.form.errors.holiday_on"
                        required
                    >
                        <DatePicker
                            id="thr-date"
                            v-model="holiday.form.holiday_on"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="thr-period"
                        v-slot="field"
                        label="Dibayar di periode"
                        :error="holiday.form.errors.period"
                        required
                    >
                        <OptionSelect
                            id="thr-period"
                            v-model="holiday.form.period"
                            class="w-full"
                            :options="months"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="self-start" :disabled="holiday.form.processing">
                        <PlusIcon aria-hidden="true" />
                        Tambah hari raya
                    </Button>
                </form>
            </CardContent>
        </Card>

        <Card data-tour="daftar-hari-raya">
            <CardHeader>
                <h2 class="text-base font-medium">Hari raya yang dicatat</h2>
            </CardHeader>
            <CardContent>
                <Empty v-if="!holidays.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><GiftIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada hari raya</EmptyTitle>
                        <EmptyDescription>Tanpa hari raya, tidak ada THR di pratinjau periode.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Hari raya</TableHead>
                            <TableHead>Tanggal</TableHead>
                            <TableHead>Dibayar di</TableHead>
                            <TableHead><span class="sr-only">Tindakan</span></TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in holidays" :key="one.id">
                            <TableCell>{{ one.name }}</TableCell>
                            <TableCell>{{ formatDate(one.holiday_on) }}</TableCell>
                            <TableCell>{{ spokenMonth(one.period) }}</TableCell>
                            <TableCell class="text-right">
                                <Button
                                    type="button"
                                    size="icon-sm"
                                    variant="ghost"
                                    :aria-label="`Hapus ${one.name}`"
                                    @click="removing = one"
                                >
                                    <Trash2Icon aria-hidden="true" />
                                </Button>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>

    <ConfirmDialog
        :open="removing !== null"
        title="Hapus hari raya ini?"
        :description="`${removing?.name ?? ''} dihapus. THR-nya hilang dari pratinjau periode yang disusun berikutnya.`"
        confirm-label="Hapus hari raya"
        :processing="holiday.removing.processing"
        destructive
        @update:open="(open: boolean) => !open && (removing = null)"
        @confirm="confirmRemoval"
    />
</template>
