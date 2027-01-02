<script setup lang="ts">
import { HandCoinsIcon, SendIcon, WalletIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Stat from '@/shared/components/layout/Stat.vue';
import Stats from '@/shared/components/layout/Stats.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { formatMonth, formatRupiah, typedRupiah } from '@/shared/lib/format';
import WithdrawalTable from '../../components/WithdrawalTable.vue';
import { useWithdrawing } from '../../composables/useEarnedWage';
import { NOT_A_PROVIDER, owedOf, termsOf } from '../../schemas/labels';
import type { Position } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { nameApp } = useAppName();

const props = defineProps<{ tenant: string; position: Position; can: { manage: boolean } }>();

const { consent, agree, form, withdraw } = useWithdrawing(props.tenant, props.position.policy.terms_version);

const policy = computed(() => props.position.policy);
const amount = computed(() => Number(typedRupiah(form.amount)) || 0);
const owed = computed(() => (amount.value > 0 ? owedOf(policy.value, amount.value) : 0));
const errors = (bag: object) => bag as Record<string, string | undefined>;
const open = computed(() => policy.value.enabled && !props.position.blocked);

const guide = computed(() => ({
    id: 'earned-wage',
    tour: [
        {
            target: 'posisi',
            title: 'Yang bisa ditarik',
            text: 'Upah yang sudah Anda hasilkan periode ini, dan berapa yang boleh ditarik sekarang setelah dikurangi potongan.',
        },
        {
            target: 'syarat',
            title: 'Syarat penarikan',
            text: 'Baca batas, biaya, dan cara pemotongannya. Anda harus menyetujuinya sebelum menarik, dan lagi bila syaratnya berubah.',
        },
        {
            target: 'tarik',
            title: 'Tarik upah',
            text: 'Isi jumlah. Penyedia mencairkannya, lalu jumlahnya dipotong dari gaji periode ini.',
        },
        {
            target: 'riwayat',
            title: 'Penarikan Anda',
            text: 'Tiap penarikan dengan statusnya dan apakah sudah dipotong dari gaji.',
        },
    ],
    steps: [
        'Penarikan memajukan gaji yang sudah menjadi hak Anda; bukan tambahan penghasilan. Jumlahnya dipotong dari slip gaji periode itu.',
        'Penarikan yang melebihi batas ditolak sebelum dikirim ke penyedia.',
        'Bila hasilnya belum diketahui, status diperbarui otomatis; jangan menarik ulang untuk jumlah yang sama.',
        'Penarikan yang tidak dibayarkan (ditolak atau tidak pernah diterima penyedia) tidak dipotong dari gaji.',
        ...(props.can.manage
            ? ['Aturan, antrean pengecualian, dan eksposur ada di menu Penggajian bagian penarikan upah.']
            : []),
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Tarik upah"
        description="Ambil sebagian upah yang sudah Anda hasilkan sebelum hari gajian."
    />

    <Notice tone="info" class="mb-6">{{ nameApp(NOT_A_PROVIDER) }}</Notice>

    <Empty v-if="!policy.enabled" class="mb-6">
        <EmptyHeader>
            <EmptyMedia variant="icon"><WalletIcon /></EmptyMedia>
            <EmptyTitle>Penarikan upah belum diaktifkan</EmptyTitle>
            <EmptyDescription>
                Perusahaan Anda belum menyalakan fitur ini.
                <template v-if="can.manage">Nyalakan di halaman aturan penarikan upah.</template>
            </EmptyDescription>
        </EmptyHeader>
    </Empty>
    <Notice v-else-if="position.blocked" tone="warning" class="mb-6">{{ position.blocked }}</Notice>

    <div class="flex flex-col gap-6">
        <Stats v-if="open" data-tour="posisi">
            <Stat
                label="Upah terhasil"
                :value="formatRupiah(position.earned)"
                :hint="position.period ? `Periode ${formatMonth(position.period)}` : ''"
                :icon="WalletIcon"
            />
            <Stat
                label="Bisa ditarik sekarang"
                :value="formatRupiah(position.available)"
                :hint="`Batas ${policy.percent_cap}% dikurangi penarikan, cicilan kasbon, dan BPJS/PPh 21 perkiraan`"
                :icon="HandCoinsIcon"
            />
            <Stat
                label="Penarikan periode ini"
                :value="`${position.made_in_period} dari ${policy.max_per_period}`"
                hint="Yang belum gagal"
                :icon="SendIcon"
            />
        </Stats>

        <div v-if="open" class="grid items-start gap-6 xl:grid-cols-2">
            <Card data-tour="syarat">
                <CardHeader>
                    <h2 class="text-base font-medium">Syarat penarikan</h2>
                    <CardDescription>Versi {{ policy.terms_version }}</CardDescription>
                </CardHeader>
                <CardContent class="flex flex-col gap-3">
                    <ul class="list-disc space-y-1 pl-5 text-sm">
                        <li v-for="line in termsOf(policy)" :key="line">{{ line }}</li>
                    </ul>
                    <p v-if="policy.terms_text" class="text-sm whitespace-pre-line text-muted-foreground">
                        {{ policy.terms_text }}
                    </p>
                    <template v-if="!position.consented">
                        <Notice v-if="errors(consent.errors).terms_version" tone="danger">
                            {{ errors(consent.errors).terms_version }}
                        </Notice>
                        <Button type="button" class="self-start" :disabled="consent.processing" @click="agree">
                            {{ consent.processing ? 'Mencatat…' : 'Saya baca dan setuju' }}
                        </Button>
                    </template>
                    <p v-else class="text-sm text-muted-foreground">Anda sudah menyetujui syarat versi ini.</p>
                </CardContent>
            </Card>

            <Card data-tour="tarik">
                <CardHeader>
                    <h2 class="text-base font-medium">Tarik upah</h2>
                    <CardDescription>
                        {{
                            position.consented
                                ? `Paling banyak ${formatRupiah(position.available)} sekarang.`
                                : 'Setujui syarat dulu.'
                        }}
                    </CardDescription>
                </CardHeader>
                <CardContent>
                    <form novalidate class="flex flex-col gap-4" @submit.prevent="withdraw">
                        <FormField
                            id="ew-amount"
                            v-slot="field"
                            label="Jumlah (Rp)"
                            :hint="
                                owed > amount
                                    ? `Dipotong dari gaji ${formatRupiah(owed)}, termasuk biaya.`
                                    : `Antara ${formatRupiah(policy.min_amount)} dan ${formatRupiah(policy.max_amount)}.`
                            "
                            :error="form.errors.amount"
                            required
                        >
                            <Input
                                id="ew-amount"
                                v-model="form.amount"
                                inputmode="numeric"
                                autocomplete="off"
                                placeholder="500000"
                                :disabled="!position.consented"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <Notice v-if="form.errors.client_key" tone="danger">{{ form.errors.client_key }}</Notice>
                        <Button
                            type="submit"
                            class="self-start"
                            :disabled="!position.consented || form.processing || position.available <= 0"
                        >
                            <SendIcon aria-hidden="true" />
                            {{ form.processing ? 'Mengirim…' : 'Tarik' }}
                        </Button>
                    </form>
                </CardContent>
            </Card>
        </div>

        <Card data-tour="riwayat">
            <CardHeader>
                <h2 class="text-base font-medium">Penarikan Anda</h2>
            </CardHeader>
            <CardContent>
                <Empty v-if="!position.history.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><WalletIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada penarikan</EmptyTitle>
                        <EmptyDescription>Penarikan yang Anda ajukan tampil di sini.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <WithdrawalTable v-else :rows="position.history" />
            </CardContent>
        </Card>
    </div>
</template>
