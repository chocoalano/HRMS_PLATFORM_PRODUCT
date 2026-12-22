<script setup lang="ts">
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { useCalibrationForm } from '../composables/useResults';
import { boxName, groupLabels, number, options, potentialLabels, score } from '../schemas/performance';
import type { Sheet } from '../types/performance';
import ChangeList from './ChangeList.vue';

/** One person on the committee's table. Give it a key of the cycle and person. */
const props = defineProps<{ tenant: string; cycle: number; person: Sheet }>();

const row = computed(() => props.person.employee);
const { form, errorOf, save, reload, outdated } = useCalibrationForm(props.tenant, props.cycle, () => row.value);
const choices = computed(() => [
    {
        value: '',
        label: row.value.potential ? `Ikut atasan (${potentialLabels[row.value.potential]})` : 'Ikut atasan',
    },
    ...options(potentialLabels),
]);
</script>

<template>
    <Card>
        <CardHeader class="flex flex-col gap-1">
            <h2 class="text-base font-medium break-words">{{ row.name }}</h2>
            <p class="text-sm text-muted-foreground">{{ row.number }} · {{ row.department ?? 'Tanpa departemen' }}</p>
            <p class="text-sm">
                Skor mentah {{ score(row.raw_score) }} · akhir {{ score(row.final_score) }} · kotak
                {{ boxName(row.box_number) }}
            </p>
            <p class="text-sm text-muted-foreground">
                Target {{ score(row.kpi) }} · kompetensi {{ score(row.competency) }} · potensi dari atasan
                {{ row.potential ? potentialLabels[row.potential].toLowerCase() : 'belum diisi' }}
            </p>
            <p v-if="row.groups.length" class="text-sm text-muted-foreground">
                {{
                    row.groups
                        .map((one) => `${groupLabels[one.group]} ${one.score ? number(one.score) : '-'}`)
                        .join(' · ')
                }}
            </p>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <Notice v-if="outdated" tone="danger">
                Anggota komite lain sudah mengubah orang ini. Tulisan Anda masih ada; baca nilai dan riwayat terbaru,
                lalu muat ulang isian sebelum menyimpan.
                <Button type="button" variant="outline" size="sm" class="mt-2 block" @click="reload">
                    Muat versi terbaru
                </Button>
            </Notice>
            <form class="flex flex-col gap-3" @submit.prevent="save">
                <div class="flex flex-col gap-1">
                    <Label for="calibrated-score">Skor terkalibrasi (kosongkan untuk skor mentah)</Label>
                    <Input
                        id="calibrated-score"
                        v-model="form.score"
                        inputmode="decimal"
                        class="w-full sm:w-40"
                        :aria-invalid="!!errorOf('score') || undefined"
                    />
                    <p v-if="errorOf('score')" class="text-sm text-destructive" role="alert">{{ errorOf('score') }}</p>
                </div>
                <div class="flex flex-col gap-1">
                    <Label for="calibrated-potential">Potensi</Label>
                    <OptionSelect
                        id="calibrated-potential"
                        v-model="form.potential"
                        :options="choices"
                        class="w-full sm:w-64"
                    />
                    <p v-if="errorOf('potential')" class="text-sm text-destructive" role="alert">
                        {{ errorOf('potential') }}
                    </p>
                </div>
                <div class="flex flex-col gap-1">
                    <Label for="calibration-reason">Alasan (wajib)</Label>
                    <Textarea
                        id="calibration-reason"
                        v-model="form.calibration_reason"
                        maxlength="1000"
                        :aria-invalid="!!errorOf('calibration_reason') || undefined"
                    />
                    <p v-if="errorOf('calibration_reason')" class="text-sm text-destructive" role="alert">
                        {{ errorOf('calibration_reason') }}
                    </p>
                </div>
                <Button type="submit" class="w-fit" :disabled="form.processing" :aria-busy="form.processing">
                    <Spinner v-if="form.processing" />
                    Simpan kalibrasi
                </Button>
            </form>
            <div class="flex flex-col gap-1">
                <h3 class="font-medium">Riwayat</h3>
                <ChangeList :changes="person.history" />
            </div>
        </CardContent>
    </Card>
</template>
