<script setup lang="ts">
import { Link } from '@inertiajs/vue3';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { RadioGroup, RadioGroupItem } from '@/shared/components/ui/radio-group';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDate } from '@/shared/lib/format';
import { candidateRoutes } from '../../api/candidates';
import { useRetentionForm } from '../../composables/useReports';
import { requestKindLabels, retentionModeHints, retentionModeLabels } from '../../schemas/report';
import type { RetentionMode, RetentionSettings, WaitingRequest } from '../../types/report';

const props = defineProps<{
    tenant: string;
    settings: RetentionSettings;
    max_months: number;
    waiting: WaitingRequest[];
    can: { open_candidates: boolean };
}>();

const { form, confirming, errorOf, review, save } = useRetentionForm(
    props.tenant,
    props.max_months,
    () => props.settings,
);
const modes = Object.keys(retentionModeLabels) as RetentionMode[];

const guide = {
    id: 'ats-retention',
    tour: [
        {
            target: 'masa',
            title: 'Masa simpan',
            text: 'Berapa lama data kandidat disimpan setelah prosesnya berakhir.',
        },
        { target: 'menunggu', title: 'Permintaan menunggu', text: 'Yang dibuang pada jalannya retensi berikutnya.' },
    ],
    steps: [
        'Hitungan mulai dari berakhirnya proses, atau dari persetujuan terakhir bila lebih baru. Selama ada lamaran berjalan, data tidak dibuang.',
        'Retensi berjalan sekali sehari. Yang sudah dibuang tidak bisa dikembalikan.',
        'Kandidat yang diterima tidak dihapus dari rekrutmen: hanya CV, bukti, dan catatannya yang dibuang.',
        'Permintaan hapus atau cabut persetujuan dicatat di halaman kandidat.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Retensi data kandidat"
        description="Berapa lama data disimpan, dan apa yang terjadi setelahnya."
    />

    <div class="grid items-start gap-4 lg:grid-cols-2">
        <Card data-tour="masa">
            <CardHeader>
                <h2 class="text-base font-medium">Pengaturan</h2>
                <CardDescription>Berlaku untuk perusahaan ini saja.</CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="review">
                    <FormField
                        id="rt-months"
                        v-slot="field"
                        label="Masa simpan (bulan)"
                        :hint="`1 sampai ${max_months} bulan. Teks persetujuan menjanjikan paling lama ${max_months} bulan.`"
                        :error="errorOf('months')"
                        required
                    >
                        <Input
                            id="rt-months"
                            v-model="form.months"
                            inputmode="numeric"
                            maxlength="2"
                            autocomplete="off"
                            class="w-24"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="flex flex-col gap-2">
                        <p id="rt-mode" class="text-sm font-medium">Setelah masa simpan habis</p>
                        <RadioGroup v-model="form.mode" aria-labelledby="rt-mode">
                            <div v-for="mode in modes" :key="mode" class="flex items-start gap-2">
                                <RadioGroupItem :id="`rt-mode-${mode}`" :value="mode" class="mt-0.5" />
                                <Label :for="`rt-mode-${mode}`" class="flex flex-col items-start gap-0.5 leading-snug">
                                    {{ retentionModeLabels[mode] }}
                                    <span class="font-normal text-muted-foreground">{{
                                        retentionModeHints[mode]
                                    }}</span>
                                </Label>
                            </div>
                        </RadioGroup>
                        <p v-if="errorOf('mode')" class="text-sm text-destructive">{{ errorOf('mode') }}</p>
                    </div>
                    <Button type="submit" class="w-fit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan
                    </Button>
                </form>
            </CardContent>
        </Card>

        <Card data-tour="menunggu">
            <CardHeader>
                <h2 class="text-base font-medium">Permintaan menunggu dijalankan</h2>
            </CardHeader>
            <CardContent>
                <p v-if="!waiting.length" class="text-sm text-muted-foreground">Tidak ada permintaan.</p>
                <ul v-else class="divide-y">
                    <li v-for="one in waiting" :key="one.candidate_id" class="py-3 text-sm first:pt-0 last:pb-0">
                        <Link
                            v-if="can.open_candidates"
                            :href="candidateRoutes.candidate(one.candidate_id)"
                            class="font-medium break-words underline underline-offset-4"
                        >
                            {{ one.name }}
                        </Link>
                        <span v-else class="font-medium">Kandidat #{{ one.candidate_id }}</span>
                        <span class="block text-muted-foreground">
                            {{ requestKindLabels[one.kind] }} · diterima {{ formatDate(one.received_on) }}
                        </span>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>

    <ConfirmDialog
        v-model:open="confirming"
        title="Simpan pengaturan ini?"
        description="Data yang sudah melewati masa simpan yang baru akan dibuang pada jalannya retensi berikutnya, paling lambat besok, dan tidak bisa dikembalikan."
        confirm-label="Simpan"
        destructive
        :processing="form.processing"
        @confirm="save"
    />
</template>
