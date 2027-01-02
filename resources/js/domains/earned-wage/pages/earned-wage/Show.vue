<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { RefreshCwIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDay, formatDateTime, formatMonth, formatRupiah } from '@/shared/lib/format';
import { earnedWageRoutes } from '../../api/routes';
import { useExceptions } from '../../composables/useEarnedWage';
import { attentionOf, deductionOf, NOT_A_PROVIDER, repaymentOf, statusLabels, statusTones } from '../../schemas/labels';
import type { Withdrawal } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { nameApp } = useAppName();

const props = defineProps<{ tenant: string; withdrawal: Withdrawal; can: { manage: boolean } }>();

const { asking, confirmation, closure, confirming, closing, refresh, confirm, close } = useExceptions(props.tenant);
const errors = (bag: object) => bag as Record<string, string | undefined>;
const found = [
    { value: 'paid', label: 'Penyedia sudah membayarkannya' },
    { value: 'not_paid', label: 'Penyedia tidak membayarkannya' },
];

const guide = {
    id: 'earned-wage-show',
    tour: [
        {
            target: 'rincian',
            title: 'Rincian',
            text: 'Jumlah, biaya, status di penyedia, dan kapan dipotong dari gaji.',
        },
        ...(props.can.manage && props.withdrawal.needs_attention
            ? [
                  {
                      target: 'tindakan',
                      title: 'Tindakan',
                      text: 'Tanyakan lagi ke penyedia, catat hasil yang Anda pastikan sendiri, atau tutup penarikan yang gagal.',
                  },
              ]
            : []),
    ],
    steps: [
        'Penarikan yang tidak dibayarkan (ditolak atau tidak pernah diterima penyedia) tidak dipotong dari gaji.',
        'Penarikan yang hasilnya belum diketahui tidak dipotong sampai hasilnya jelas.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Penarikan upah" :description="`Diajukan ${formatDay(withdrawal.requested_on)}`" />

    <Notice tone="info" class="mb-6">{{ nameApp(NOT_A_PROVIDER) }}</Notice>
    <Notice v-if="errors(asking.errors).withdrawal" tone="danger" class="mb-6">
        {{ errors(asking.errors).withdrawal }}
    </Notice>

    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <Card data-tour="rincian">
            <CardHeader>
                <div class="flex flex-wrap items-center justify-between gap-2">
                    <h2 class="text-base font-medium">{{ formatRupiah(withdrawal.amount) }}</h2>
                    <Badge :variant="statusTones[withdrawal.status]">{{ statusLabels[withdrawal.status] }}</Badge>
                </div>
                <CardDescription v-if="can.manage && withdrawal.who">
                    {{ withdrawal.who }} <span v-if="withdrawal.number">({{ withdrawal.number }})</span>
                </CardDescription>
            </CardHeader>
            <CardContent>
                <dl class="grid gap-x-6 gap-y-3 text-sm sm:grid-cols-2">
                    <div>
                        <dt class="text-muted-foreground">Dipotong dari gaji</dt>
                        <dd class="font-medium">{{ deductionOf(withdrawal) }}</dd>
                    </div>
                    <div>
                        <dt class="text-muted-foreground">Biaya</dt>
                        <dd>
                            {{ formatRupiah(withdrawal.fee) }}
                            <span class="text-muted-foreground">
                                ({{
                                    withdrawal.fee_bearer === 'employee'
                                        ? 'ditanggung karyawan'
                                        : 'ditanggung perusahaan'
                                }})
                            </span>
                        </dd>
                    </div>
                    <div>
                        <dt class="text-muted-foreground">Periode payroll</dt>
                        <dd>{{ formatMonth(withdrawal.period) }}</dd>
                    </div>
                    <div>
                        <dt class="text-muted-foreground">Pemotongan</dt>
                        <dd>{{ withdrawal.status === 'failed' ? '-' : repaymentOf(withdrawal) }}</dd>
                    </div>
                    <div v-if="withdrawal.provider_reference">
                        <dt class="text-muted-foreground">Nomor di penyedia</dt>
                        <dd class="break-all">{{ withdrawal.provider_reference }}</dd>
                    </div>
                    <div v-if="withdrawal.settled_at">
                        <dt class="text-muted-foreground">Selesai</dt>
                        <dd>{{ formatDateTime(withdrawal.settled_at) }}</dd>
                    </div>
                    <div v-if="withdrawal.last_error" class="sm:col-span-2">
                        <dt class="text-muted-foreground">Alasan terakhir</dt>
                        <dd>{{ withdrawal.last_error }}</dd>
                    </div>
                    <div v-if="withdrawal.note" class="sm:col-span-2">
                        <dt class="text-muted-foreground">Catatan Finance</dt>
                        <dd class="whitespace-pre-line">{{ withdrawal.note }}</dd>
                    </div>
                </dl>
            </CardContent>
        </Card>

        <Card v-if="can.manage && withdrawal.needs_attention" data-tour="tindakan">
            <CardHeader>
                <h2 class="text-base font-medium">Perlu ditangani</h2>
                <CardDescription>{{ attentionOf(withdrawal.status) }}</CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-2">
                <Button
                    v-if="withdrawal.status === 'unknown'"
                    type="button"
                    variant="outline"
                    class="self-start"
                    :disabled="asking.processing"
                    @click="refresh(withdrawal.id)"
                >
                    <RefreshCwIcon aria-hidden="true" />
                    {{ asking.processing ? 'Menanyakan…' : 'Tanya penyedia lagi' }}
                </Button>
                <Button
                    v-if="withdrawal.status === 'unknown'"
                    type="button"
                    variant="outline"
                    class="self-start"
                    @click="confirming = withdrawal.id"
                >
                    Catat hasil yang saya pastikan
                </Button>
                <Button
                    v-if="withdrawal.status === 'failed'"
                    type="button"
                    variant="outline"
                    class="self-start"
                    @click="closing = withdrawal.id"
                >
                    Tutup penarikan
                </Button>
            </CardContent>
        </Card>

        <Link :href="earnedWageRoutes.page" class="text-sm underline">Kembali ke penarikan</Link>
    </div>

    <Dialog :open="confirming !== null" @update:open="confirming = $event ? confirming : null">
        <DialogContent>
            <DialogHeader>
                <DialogTitle>Catat hasil penarikan</DialogTitle>
                <DialogDescription>
                    Pastikan dulu ke penyedia. Hasil yang dicatat menentukan apakah jumlahnya dipotong dari gaji.
                </DialogDescription>
            </DialogHeader>
            <form id="ew-confirm" novalidate class="flex flex-col gap-4" @submit.prevent="confirm">
                <FormField id="ew-found" v-slot="field" label="Hasil" :error="confirmation.errors.found" required>
                    <OptionSelect
                        id="ew-found"
                        v-model="confirmation.found"
                        :options="found"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="ew-confirm-note"
                    v-slot="field"
                    label="Bagaimana Anda memastikannya"
                    :error="confirmation.errors.note"
                    required
                >
                    <Textarea
                        id="ew-confirm-note"
                        v-model="confirmation.note"
                        maxlength="500"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
            </form>
            <DialogFooter>
                <Button type="button" variant="outline" @click="confirming = null">Batal</Button>
                <Button type="submit" form="ew-confirm" :disabled="confirmation.processing">Catat</Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>

    <Dialog :open="closing !== null" @update:open="closing = $event ? closing : null">
        <DialogContent>
            <DialogHeader>
                <DialogTitle>Tutup penarikan yang gagal</DialogTitle>
                <DialogDescription
                    >Tulis apa yang sudah dilakukan. Penarikan ini tidak dipotong dari gaji.</DialogDescription
                >
            </DialogHeader>
            <form id="ew-close" novalidate class="flex flex-col gap-4" @submit.prevent="close">
                <FormField id="ew-close-note" v-slot="field" label="Catatan" :error="closure.errors.note" required>
                    <Textarea
                        id="ew-close-note"
                        v-model="closure.note"
                        maxlength="500"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
            </form>
            <DialogFooter>
                <Button type="button" variant="outline" @click="closing = null">Batal</Button>
                <Button type="submit" form="ew-close" :disabled="closure.processing">Tutup</Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>
</template>
