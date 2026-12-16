<script setup lang="ts">
import { DownloadIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import RateForms from '../../components/RateForms.vue';
import RatesList from '../../components/RatesList.vue';
import { useDefaultRates, useSettings } from '../../composables/useStatutory';
import { riskClasses, statutoryDisclaimer } from '../../schemas/labels';
import type { RateGroup, StatutorySettings } from '../../types';

const props = defineProps<{
    tenant: string;
    settings: StatutorySettings;
    groups: RateGroup[];
    unverified: number;
    has_rates: boolean;
}>();

const guide = {
    id: 'statutory-rates',
    tour: [
        {
            target: 'pengaturan',
            title: 'Saklar perhitungan',
            text: 'Selama mati, penggajian berjalan seperti sebelumnya, tanpa BPJS, PPh 21, dan THR.',
        },
        {
            target: 'daftar-tarif',
            title: 'Tarif yang tersimpan',
            text: 'Setiap tarif punya tanggal berlaku, peraturan sumber, dan tanda sudah atau belum diverifikasi.',
        },
        {
            target: 'tambah-tarif',
            title: 'Tambah tarif',
            text: 'Untuk peraturan baru. Periode yang sudah dikunci tidak ikut berubah.',
        },
    ],
    steps: [
        'Muat tarif bawaan sekali, lalu periksa sumber dan tanda verifikasinya.',
        'Pilih kelas risiko JKK perusahaan, lalu nyalakan perhitungan.',
        'Isi status PTKP tiap karyawan di halaman Pajak karyawan, dan hari raya THR di halaman Hari raya.',
        'Susun pratinjau periode. BPJS, PPh 21, dan THR muncul sebagai baris tersendiri.',
        'Ganti tarif dengan menambah baris baru yang berlaku sejak tanggal peraturannya.',
    ],
};

const settings = useSettings(props.tenant, props.settings);
const defaults = useDefaultRates(props.tenant);
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Tarif BPJS dan pajak"
        description="Tarif yang dipakai menghitung BPJS, PPh 21, dan THR, dengan peraturan sumbernya."
    />

    <div class="flex flex-col gap-6">
        <Notice tone="info" title="Perhatikan">{{ statutoryDisclaimer }}</Notice>
        <Notice v-if="unverified" tone="warning" title="Ada tarif yang belum diverifikasi">
            {{ unverified }} kelompok tarif belum diverifikasi dengan peraturannya. Periksa sebelum dipakai untuk
            membayar gaji atau menyetor pajak.
        </Notice>

        <Card data-tour="pengaturan" class="max-w-xl">
            <CardHeader>
                <h2 class="text-base font-medium">Pengaturan</h2>
                <CardDescription>
                    Berlaku untuk periode yang disusun sesudah disimpan. Periode lama tetap seperti saat dikunci.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="settings.save">
                    <div class="flex items-start gap-2">
                        <Checkbox
                            id="stat-enabled"
                            :model-value="settings.form.enabled"
                            @update:model-value="settings.form.enabled = $event === true"
                        />
                        <Label for="stat-enabled" class="flex flex-col items-start gap-1 font-normal">
                            Hitung BPJS, PPh 21, dan THR di penggajian
                            <span class="text-muted-foreground">
                                Periode yang disusun berikutnya memakai kontrak ekspor v2.
                            </span>
                        </Label>
                    </div>
                    <FormField
                        id="stat-risk"
                        v-slot="field"
                        label="Kelas risiko JKK"
                        hint="Menurut jenis usaha perusahaan. Menentukan iuran JKK yang ditanggung pemberi kerja."
                        :error="settings.form.errors.risk_class"
                    >
                        <OptionSelect
                            id="stat-risk"
                            v-model="settings.form.risk_class"
                            class="w-full"
                            :options="riskClasses"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" variant="outline" class="self-start" :disabled="settings.form.processing">
                        Simpan pengaturan
                    </Button>
                </form>
            </CardContent>
        </Card>

        <div v-if="!has_rates" class="flex flex-col items-start gap-2">
            <Button type="button" :disabled="defaults.form.processing" @click="defaults.load">
                <DownloadIcon aria-hidden="true" />
                Muat tarif bawaan
            </Button>
            <p class="text-sm text-muted-foreground">
                Tarif bawaan memuat tabel TER, lapisan Pasal 17, PTKP, dan iuran BPJS, masing-masing dengan peraturan
                sumbernya.
            </p>
        </div>

        <RatesList :groups="groups" />
        <RateForms :tenant="tenant" />
    </div>
</template>
