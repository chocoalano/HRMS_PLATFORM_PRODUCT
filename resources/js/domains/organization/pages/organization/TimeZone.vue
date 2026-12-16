<script setup lang="ts">
import { GlobeIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { formatDate, formatDateTime, todayInZone } from '@/shared/lib/format';
import { useTimeZone } from '../../composables/useTimeZone';
import type { TimeZoneChoice } from '../../types';

const props = defineProps<{
    tenant: string;
    time_zone: TimeZoneChoice;
    choices: TimeZoneChoice[];
    /** Periods that are locked or handed to finance and not yet acknowledged. */
    fixed_periods: number;
    /** The moment the page was made, as an ISO 8601 instant. */
    now: string;
}>();

const { form, unchanged, dayThere, save } = useTimeZone(props.tenant, props.time_zone.name);

const options = props.choices.map((one) => ({ value: one.name, label: one.label }));
const utcDay = todayInZone(new Date(props.now), 'UTC');

const guide = {
    id: 'organization-time-zone',
    tour: [
        {
            target: 'zona-sekarang',
            title: 'Zona sekarang',
            text: 'Zona yang dipakai seluruh aplikasi untuk menentukan tanggal hari ini dan jam yang ditampilkan.',
        },
        {
            target: 'pilih-zona',
            title: 'Pilih zona',
            text: 'Indonesia ada di urutan teratas: WIB, WITA, dan WIT. Zona lain diurutkan menurut abjad.',
        },
        {
            target: 'peringatan-zona',
            title: 'Yang berubah dan tidak',
            text: 'Data yang sudah tersimpan tidak berubah. Hanya tanggal yang dibaca sesudah perubahan yang mengikuti zona baru.',
        },
        {
            target: 'simpan-zona',
            title: 'Simpan',
            text: 'Perubahan dicatat di jejak audit beserta zona lama dan baru.',
        },
    ],
    steps: [
        'Pilih zona waktu tempat perusahaan bekerja. Bila belum pernah dipilih, aplikasi memakai Asia/Jakarta (WIB).',
        'Zona ini menentukan tanggal "hari ini": tanggal klaim, pengajuan cuti dan lembur, tanggal penarikan upah, periode payroll berjalan, dan laporan. Jam di layar juga ditampilkan menurut zona ini, bukan zona peramban.',
        'Absensi tetap memakai zona tiap lokasi. Zona perusahaan hanya dipakai bila karyawan belum ditempatkan di lokasi.',
        'Mengubah zona tidak mengubah data yang sudah tersimpan. Bila ada periode payroll yang terkunci atau diserahkan tetapi belum diakui Finance, Anda diminta menyatakan sudah memahaminya.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Zona waktu perusahaan"
        description="Zona yang dipakai untuk menentukan tanggal dan jam di seluruh aplikasi."
    />

    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <Card>
            <CardHeader>
                <h2 class="flex items-center gap-2 text-base font-medium">
                    <GlobeIcon class="size-4" aria-hidden="true" />
                    Zona waktu
                </h2>
                <CardDescription data-tour="zona-sekarang">
                    Sekarang: <strong>{{ time_zone.label }}</strong>.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="save">
                    <FormField
                        id="time-zone"
                        v-slot="field"
                        data-tour="pilih-zona"
                        label="Zona waktu"
                        hint="Pilih zona tempat perusahaan bekerja. Ketik huruf pertama untuk melompat di daftar."
                        :error="form.errors.time_zone"
                        required
                    >
                        <OptionSelect
                            id="time-zone"
                            v-model="form.time_zone"
                            :options="options"
                            aria-label="Zona waktu"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>

                    <p class="text-sm" data-testid="day-there">
                        Pada saat ini di zona terpilih tanggalnya
                        <strong>{{ formatDate(dayThere) }}</strong>; menurut UTC
                        <strong>{{ formatDate(utcDay) }}</strong>. Antara tengah malam dan pagi hari waktu setempat,
                        kedua tanggal ini bisa berbeda.
                    </p>

                    <div data-tour="peringatan-zona" class="flex flex-col gap-3">
                        <Notice tone="warning" title="Yang berubah, dan yang tidak">
                            Tanggal yang sudah tersimpan (klaim, cuti, penarikan upah, periode payroll) tidak berubah.
                            Hanya tanggal yang ditentukan sesudah perubahan ini yang mengikuti zona baru, termasuk "hari
                            ini" untuk periode yang sedang berjalan. Jam di layar ditampilkan menurut zona ini.
                        </Notice>
                        <Notice v-if="fixed_periods > 0" tone="danger" title="Ada periode payroll yang belum selesai">
                            {{ fixed_periods }} periode payroll masih terkunci atau sudah diserahkan dan belum diakui
                            Finance. Angkanya tidak ikut berubah, tetapi tanggal yang ditentukan sesudah ini bisa jatuh
                            ke periode yang berbeda dari sebelumnya.
                        </Notice>
                        <div v-if="fixed_periods > 0" class="flex items-start gap-2">
                            <Checkbox
                                id="time-zone-knows"
                                :model-value="form.knows"
                                :aria-invalid="form.errors.knows ? true : undefined"
                                @update:model-value="form.knows = $event === true"
                            />
                            <Label for="time-zone-knows" class="leading-snug">
                                Saya mengerti dan tetap ingin mengubah zona waktu.
                            </Label>
                        </div>
                        <p v-if="form.errors.knows" class="text-sm text-destructive">{{ form.errors.knows }}</p>
                    </div>

                    <div>
                        <Button type="submit" data-tour="simpan-zona" :disabled="form.processing || unchanged">
                            Simpan zona waktu
                        </Button>
                    </div>
                </form>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Sekarang</h2>
            </CardHeader>
            <CardContent class="flex flex-col gap-2 text-sm">
                <p>Jam perusahaan: <strong>{{ formatDateTime(now) }}</strong></p>
                <p class="text-muted-foreground">
                    Absensi memakai zona tiap lokasi. Zona ini dipakai bila karyawan belum ditempatkan di lokasi, dan
                    untuk semua tanggal lain.
                </p>
            </CardContent>
        </Card>
    </div>
</template>
