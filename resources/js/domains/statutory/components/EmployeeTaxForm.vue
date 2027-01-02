<script setup lang="ts">
import { SaveIcon, XIcon } from '@lucide/vue';
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { contributionLabels, residencyOptions } from '../schemas/labels';
import type { ContributionKind, TaxEmployee } from '../types';
import { useAppName } from '@/shared/composables/useAppName';

const { appName } = useAppName();

const props = defineProps<{
    employee: TaxEmployee;
    statuses: string[];
    status: string;
    taxBorne: boolean;
    grossUp: boolean;
    foreignNational: boolean;
    residency: string;
    domesticFrom: string;
    domesticUntil: string;
    exclusions: Record<ContributionKind, { on: boolean; reason: string }>;
    errors: Partial<Record<string, string>>;
    leftOutError: string | undefined;
    processing: boolean;
}>();

defineEmits<{
    'update:status': [value: string];
    'update:taxBorne': [value: boolean];
    'update:grossUp': [value: boolean];
    'update:foreignNational': [value: boolean];
    'update:residency': [value: string];
    'update:domesticFrom': [value: string];
    'update:domesticUntil': [value: string];
    save: [];
    cancel: [];
}>();

const kinds = Object.keys(contributionLabels) as ContributionKind[];
const domestic = computed(() => props.residency === 'domestic');
</script>

<template>
    <Card data-tour="form-pajak" class="max-w-2xl">
        <CardHeader>
            <h2 class="text-base font-medium">{{ employee.name }}</h2>
            <CardDescription>
                {{ employee.number }}. Status PTKP ditulis ke data karyawan, tempat NPWP dan NIK-nya disimpan.
            </CardDescription>
        </CardHeader>
        <CardContent>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="$emit('save')">
                <FormField
                    id="tax-status"
                    v-slot="field"
                    label="Status PTKP"
                    hint="Tanpa status, PPh 21 karyawan ini tidak bisa dihitung dan periode tidak bisa dikunci. Hanya TK/0 sampai TK/3 dan K/0 sampai K/3 yang didukung: PP 58/2023 Pasal 2 ayat (4) tidak mengenal K/I maupun HB."
                    :error="errors.status"
                >
                    <OptionSelect
                        id="tax-status"
                        :model-value="status"
                        class="w-full"
                        :options="[
                            { value: '', label: 'Belum diisi' },
                            ...statuses.map((one) => ({ value: one, label: one })),
                        ]"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                        @update:model-value="$emit('update:status', String($event))"
                    />
                </FormField>

                <div class="flex flex-col gap-3 rounded-lg border p-4" role="group" aria-labelledby="subject-title">
                    <h3 id="subject-title" class="text-sm font-medium">Karyawan asing dan subjek pajak</h3>
                    <p class="text-sm text-muted-foreground">
                        Apakah orang asing menjadi subjek pajak dalam negeri ditentukan HR (tinggal di Indonesia atau
                        lebih dari 183 hari dalam 12 bulan, UU PPh Pasal 2 ayat 3). {{ appName }} tidak menghitung
                        harinya.
                    </p>
                    <div class="flex items-start gap-2">
                        <Checkbox
                            id="tax-foreign-national"
                            :model-value="foreignNational"
                            @update:model-value="$emit('update:foreignNational', $event === true)"
                        />
                        <Label for="tax-foreign-national" class="flex flex-col items-start gap-1 font-normal">
                            Warga negara asing (WNA)
                            <span class="text-muted-foreground leading-snug">
                                Dipakai untuk kolom WNI/WNA pada data bukti potong. Tidak mengubah cara hitung.
                            </span>
                        </Label>
                    </div>
                    <FormField
                        id="tax-residency"
                        v-slot="field"
                        label="Subjek pajak"
                        hint="Subjek pajak luar negeri dipotong PPh Pasal 26 final 20% dari seluruh penghasilan bruto, tanpa PTKP. Tarif P3B tidak dihitung."
                        :error="errors.residency"
                    >
                        <OptionSelect
                            id="tax-residency"
                            :model-value="residency"
                            class="w-full"
                            :options="residencyOptions"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                            @update:model-value="$emit('update:residency', String($event))"
                        />
                    </FormField>
                    <div v-if="domestic" class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="tax-domestic-from"
                            v-slot="field"
                            label="Menjadi subjek pajak dalam negeri sejak"
                            hint="Isi bila baru menjadi subjek pajak dalam negeri setelah Januari. Penghasilan setahun dijadikan setahun penuh lalu pajaknya diproporsikan (PMK 168/2023 Lampiran I.2.6.c)."
                            :error="errors.domestic_from"
                        >
                            <DatePicker
                                id="tax-domestic-from"
                                :model-value="domesticFrom"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                                @update:model-value="$emit('update:domesticFrom', String($event ?? ''))"
                            />
                        </FormField>
                        <FormField
                            id="tax-domestic-until"
                            v-slot="field"
                            label="Hari terakhir sebagai subjek pajak dalam negeri"
                            hint="Isi bila berhenti menjadi subjek pajak dalam negeri sebelum Desember, misalnya meninggalkan Indonesia."
                            :error="errors.domestic_until"
                        >
                            <DatePicker
                                id="tax-domestic-until"
                                :model-value="domesticUntil"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                                @update:model-value="$emit('update:domesticUntil', String($event ?? ''))"
                            />
                        </FormField>
                    </div>
                </div>

                <div class="flex flex-col gap-3 rounded-lg border p-4" role="group" aria-labelledby="borne-title">
                    <h3 id="borne-title" class="text-sm font-medium">Pajak ditanggung perusahaan</h3>
                    <div class="flex items-start gap-2">
                        <Checkbox
                            id="tax-borne"
                            :model-value="taxBorne"
                            @update:model-value="$emit('update:taxBorne', $event === true)"
                        />
                        <Label for="tax-borne" class="flex flex-col items-start gap-1 font-normal">
                            PPh 21 ditanggung perusahaan
                            <span class="text-muted-foreground leading-snug">
                                Pajaknya tidak dipotong dari gaji. Tanpa gross-up, pajak itu tidak ditambahkan ke
                                penghasilan bruto, padahal PMK 168/2023 menganggapnya penghasilan.
                            </span>
                        </Label>
                    </div>
                    <div class="flex items-start gap-2">
                        <Checkbox
                            id="tax-gross-up"
                            :model-value="grossUp"
                            :disabled="!taxBorne"
                            @update:model-value="$emit('update:grossUp', $event === true)"
                        />
                        <Label for="tax-gross-up" class="flex flex-col items-start gap-1 font-normal">
                            Gross-up: tunjangan PPh 21 sebesar pajaknya
                            <span class="text-muted-foreground leading-snug">
                                Pajak yang ditanggung ditambahkan sebagai tunjangan PPh 21 dan ikut menjadi penghasilan
                                bruto (PMK 168/2023 Lampiran I.4). Dasar iuran BPJS tidak berubah. Gaji bersih karyawan
                                tetap. Tidak tersedia untuk yang belum punya NPWP maupun NIK, dan tidak untuk PPh Pasal
                                26.
                            </span>
                        </Label>
                    </div>
                </div>

                <div class="flex flex-col gap-3 rounded-lg border p-4" role="group" aria-labelledby="left-out-title">
                    <h3 id="left-out-title" class="text-sm font-medium">Iuran yang tidak dikenakan</h3>
                    <p class="text-sm text-muted-foreground">
                        Centang iuran yang tidak berlaku bagi karyawan ini, misalnya JP bagi yang sudah melewati usia
                        pensiun, dan tulis alasannya.
                    </p>
                    <div v-for="kind in kinds" :key="kind" class="flex flex-col gap-2 sm:flex-row sm:items-center">
                        <div class="flex w-40 items-center gap-2">
                            <Checkbox
                                :id="`left-${kind}`"
                                :model-value="exclusions[kind].on"
                                @update:model-value="exclusions[kind].on = $event === true"
                            />
                            <Label :for="`left-${kind}`" class="font-normal">{{ contributionLabels[kind] }}</Label>
                        </div>
                        <Input
                            v-if="exclusions[kind].on"
                            v-model="exclusions[kind].reason"
                            :aria-label="`Alasan ${contributionLabels[kind]} tidak dikenakan`"
                            placeholder="Alasan"
                            maxlength="200"
                            autocomplete="off"
                            class="sm:flex-1"
                        />
                    </div>
                    <p v-if="leftOutError" class="text-sm text-destructive" role="alert">
                        {{ leftOutError }}
                    </p>
                </div>

                <div class="flex gap-2">
                    <Button type="submit" :disabled="processing">
                        <SaveIcon aria-hidden="true" />
                        Simpan
                    </Button>
                    <Button type="button" variant="outline" :disabled="processing" @click="$emit('cancel')">
                        <XIcon aria-hidden="true" />
                        Batal
                    </Button>
                </div>
            </form>
        </CardContent>
    </Card>
</template>
