<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { DownloadIcon, LockIcon, SendIcon, UndoIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Input } from '@/shared/components/ui/input';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDate, formatDateTime } from '@/shared/lib/format';
import { payrollRoutes } from '../../api/routes';
import ExceptionList from '../../components/ExceptionList.vue';
import ReadinessChecklist from '../../components/ReadinessChecklist.vue';
import SnapshotTable from '../../components/SnapshotTable.vue';
import { useCutoffActions } from '../../composables/usePayroll';
import {
    deliveryStateLabels,
    lockBlock,
    nextStep,
    rupiah,
    spokenMonth,
    stateLabels,
    taxDisclaimer,
} from '../../schemas/labels';
import type {
    Cutoff,
    DeliveryState,
    EmployeeLines,
    HandedOver,
    PeriodException,
    PeriodLink,
    Readiness,
} from '../../types';

const props = defineProps<{
    tenant: string;
    month: string;
    from: string;
    to: string;
    cutoff: Cutoff;
    readiness: Readiness;
    employees: EmployeeLines[];
    exceptions: PeriodException[];
    export: HandedOver | null;
    delivery: DeliveryState | null;
    periods: PeriodLink[];
    prepared_by_me: boolean;
    statutory_enabled: boolean;
    can: { manage: boolean; lock: boolean; reopen: boolean; statutory: boolean };
}>();

const actions = useCutoffActions(props.tenant, props.month);
const { acknowledgement, reopening } = actions;

const handed = computed(() => props.export);
const block = computed(() => lockBlock(props.readiness.blockers, props.prepared_by_me));
const fixed = computed(() => ['locked', 'exported', 'acknowledged'].includes(props.cutoff.state));
const refused = computed(() => (actions.preview.errors as Record<string, string | undefined>).period);
const lockRefused = computed(() => (actions.locking.errors as Record<string, string | undefined>).period);

const guide = computed(() => ({
    id: 'payroll-cutoff',
    tour: [
        {
            target: 'status',
            title: 'Di mana periode ini',
            text: 'Pratinjau, terkunci, diserahkan ke Finance, lalu diakui Finance. Satu langkah ke depan sekali.',
        },
        {
            target: 'kesiapan',
            title: 'Syarat mengunci',
            text: 'Pengajuan yang belum diputuskan menghalangi penguncian; peringatan hanya perlu dibaca.',
        },
        {
            target: 'rincian',
            title: 'Rincian yang dikunci',
            text: 'Upah, potongan, lembur, reimbursement, dan cicilan kasbon tiap karyawan.',
        },
        {
            target: 'pengecualian',
            title: 'Pengecualian',
            text: 'Cicilan yang tidak terpotong utuh dan selisih total dengan Finance, sampai diselesaikan.',
        },
        {
            target: 'pengiriman',
            title: 'Kiriman ke akuntansi',
            text: 'Apakah serah-terima sudah diterima sistem akuntansi. Itu berbeda dari pengakuan Finance.',
        },
        {
            target: 'periode',
            title: 'Periode lain',
            text: 'Pindah ke periode yang sudah pernah disusun.',
        },
    ],
    steps: [
        'Susun pratinjau; angkanya dihitung dari data terbaru dan boleh disusun ulang.',
        'Orang lain yang berwenang mengunci periode setelah syarat terpenuhi. Penyusun tidak bisa mengunci sendiri.',
        'Serahkan ke Finance, lalu unduh berkasnya. Finance mengakui total yang diterima dengan nomor referensi.',
        props.cutoff.statutory
            ? 'BPJS, PPh 21, dan THR dihitung dari tarif yang tersimpan. Hasilnya bukan pengganti konsultan pajak.'
            : 'Periode ini belum menghitung PPh 21, BPJS, dan THR; yang tampil adalah rincian upah, bukan slip gaji.',
        ...(props.can.reopen
            ? ['Periode terkunci dibuka kembali dengan alasan; versi baru berawal dari pratinjau.']
            : []),
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="`Periode payroll ${spokenMonth(month)}`"
        :description="`${formatDate(from)} – ${formatDate(to)}. Dikunci dan diserahkan ke Finance dari sini; tidak ada pembayaran di aplikasi ini.`"
    />

    <Notice v-if="refused" tone="danger" class="mb-6">{{ refused }}</Notice>
    <Notice v-if="lockRefused" tone="danger" class="mb-6">{{ lockRefused }}</Notice>

    <div class="grid grid-cols-[minmax(0,1fr)] items-start gap-6 2xl:grid-cols-[minmax(0,3fr)_minmax(0,1fr)]">
        <div class="flex flex-col gap-6">
            <Card data-tour="status">
                <CardHeader>
                    <div class="flex flex-wrap items-center justify-between gap-3">
                        <h2 class="text-base font-medium">
                            {{ stateLabels[cutoff.state] }}
                            <Badge variant="outline" class="ml-2">Versi {{ cutoff.version }}</Badge>
                        </h2>
                        <p class="text-lg font-semibold tabular-nums">
                            {{ rupiah(cutoff.total) }}
                        </p>
                    </div>
                    <CardDescription>{{ nextStep(cutoff.state) }}</CardDescription>
                </CardHeader>
                <CardContent class="flex flex-col gap-4">
                    <p v-if="cutoff.prepared_at" class="text-sm text-muted-foreground">
                        Disusun {{ formatDateTime(cutoff.prepared_at) }}
                        <template v-if="cutoff.locked_at"> · Dikunci {{ formatDateTime(cutoff.locked_at) }}</template>
                    </p>
                    <Notice v-if="cutoff.reopen_reason" tone="info">
                        Dibuka kembali: {{ cutoff.reopen_reason }}
                    </Notice>

                    <div class="flex flex-wrap items-center gap-2">
                        <Button
                            v-if="can.manage && !fixed && cutoff.state !== 'acknowledged'"
                            variant="outline"
                            :disabled="actions.preview.processing"
                            @click="actions.compose"
                        >
                            {{
                                actions.preview.processing
                                    ? 'Menyusun…'
                                    : cutoff.state === 'open'
                                      ? 'Susun pratinjau'
                                      : 'Susun ulang'
                            }}
                        </Button>
                        <ConfirmDialog
                            v-if="can.lock && cutoff.state === 'preview'"
                            title="Kunci periode ini?"
                            description="Reimbursement dan cicilan kasbon yang ikut dikaitkan ke periode ini dan tidak bisa berubah lagi kecuali periode dibuka kembali."
                            confirm-label="Kunci periode"
                            :processing="actions.locking.processing"
                            @confirm="actions.lock"
                        >
                            <template #trigger>
                                <Button :disabled="block !== null">
                                    <LockIcon aria-hidden="true" />
                                    Kunci
                                </Button>
                            </template>
                        </ConfirmDialog>
                        <Button
                            v-if="can.manage && cutoff.state === 'locked'"
                            :disabled="actions.handing.processing"
                            @click="actions.handOver"
                        >
                            <SendIcon aria-hidden="true" />
                            {{ actions.handing.processing ? 'Menyerahkan…' : 'Serahkan ke Finance' }}
                        </Button>
                        <template v-if="handed">
                            <Button as-child variant="outline">
                                <a :href="payrollRoutes.file(month, 'csv')" download>
                                    <DownloadIcon aria-hidden="true" />
                                    CSV
                                </a>
                            </Button>
                            <Button as-child variant="outline">
                                <a :href="payrollRoutes.file(month, 'json')" download>
                                    <DownloadIcon aria-hidden="true" />
                                    JSON
                                </a>
                            </Button>
                        </template>
                        <ConfirmDialog
                            v-if="can.reopen && fixed"
                            v-model:open="actions.reopens.value"
                            title="Buka kembali periode ini?"
                            description="Periode kembali ke pratinjau dengan versi baru. Yang sudah ditandai dibayar dikembalikan."
                            confirm-label="Buka kembali"
                            destructive
                            :processing="reopening.processing"
                            @confirm="actions.reopen"
                        >
                            <template #trigger>
                                <Button variant="outline">
                                    <UndoIcon aria-hidden="true" />
                                    Buka kembali
                                </Button>
                            </template>
                            <FormField
                                id="reopen-reason"
                                v-slot="field"
                                label="Alasan"
                                :error="reopening.errors.reason"
                                required
                            >
                                <Textarea
                                    id="reopen-reason"
                                    v-model="reopening.reason"
                                    maxlength="500"
                                    :aria-invalid="field.invalid"
                                    :aria-describedby="field.describedby"
                                />
                            </FormField>
                        </ConfirmDialog>
                    </div>
                    <p v-if="can.lock && cutoff.state === 'preview' && block" class="text-sm text-muted-foreground">
                        Belum bisa dikunci. {{ block }}
                    </p>

                    <form
                        v-if="can.manage && cutoff.state === 'exported'"
                        novalidate
                        class="grid gap-4 border-t pt-4 sm:grid-cols-2"
                        @submit.prevent="actions.acknowledge"
                    >
                        <FormField
                            id="ack-ref"
                            v-slot="field"
                            label="Nomor referensi Finance"
                            :error="acknowledgement.errors.reference"
                            required
                        >
                            <Input
                                id="ack-ref"
                                v-model="acknowledgement.reference"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="ack-total"
                            v-slot="field"
                            label="Total diterima (Rp)"
                            :hint="`Total yang diserahkan ${rupiah(cutoff.total)}.`"
                            :error="acknowledgement.errors.received_total"
                            required
                        >
                            <Input
                                id="ack-total"
                                v-model="acknowledgement.received_total"
                                inputmode="numeric"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <Button type="submit" class="self-start" :disabled="acknowledgement.processing">Akui</Button>
                    </form>
                    <p v-if="delivery" class="text-sm text-muted-foreground" data-tour="pengiriman">
                        Kiriman ke sistem akuntansi:
                        <Badge :variant="delivery.status === 'failed' ? 'destructive' : 'outline'">
                            {{ deliveryStateLabels[delivery.status] }}
                        </Badge>
                        <template v-if="delivery.status === 'accepted'">
                            Diterima penerima bukan berarti diakui Finance.
                        </template>
                        <template v-else-if="delivery.last_error"> {{ delivery.last_error }}</template>
                    </p>
                    <p v-if="handed?.acknowledged_ref" class="text-sm text-muted-foreground">
                        Diakui dengan referensi {{ handed.acknowledged_ref }}, total
                        {{ rupiah(handed.acknowledged_total ?? 0) }}.
                    </p>
                </CardContent>
            </Card>

            <Card v-if="cutoff.state === 'open' || cutoff.state === 'preview'">
                <CardHeader>
                    <h2 class="text-base font-medium">Syarat mengunci</h2>
                </CardHeader>
                <CardContent><ReadinessChecklist :readiness="readiness" /></CardContent>
            </Card>

            <Card v-if="exceptions.length">
                <CardHeader>
                    <h2 class="text-base font-medium">Pengecualian</h2>
                    <CardDescription>Selesaikan sebelum periode diakui Finance.</CardDescription>
                </CardHeader>
                <CardContent>
                    <ExceptionList :tenant="tenant" :exceptions="exceptions" :can-solve="can.manage" :fixed="fixed" />
                </CardContent>
            </Card>

            <Card data-tour="rincian">
                <CardHeader>
                    <h2 class="text-base font-medium">Rincian per karyawan</h2>
                    <CardDescription v-if="cutoff.statutory">
                        Termasuk iuran BPJS, PPh 21, dan THR. {{ taxDisclaimer }}
                    </CardDescription>
                    <CardDescription v-else>
                        Rincian upah, bukan slip gaji: PPh 21, BPJS, dan THR tidak ikut dihitung di periode ini.
                    </CardDescription>
                    <Notice v-if="!cutoff.statutory && !statutory_enabled && can.statutory" tone="info" class="mt-2">
                        Perhitungan PPh 21, BPJS, dan THR belum diaktifkan.
                        <Link href="/statutory/rates" class="underline">Atur di Tarif dan iuran</Link>, lalu susun ulang
                        pratinjau.
                    </Notice>
                </CardHeader>
                <CardContent><SnapshotTable :employees="employees" /></CardContent>
            </Card>
        </div>

        <Card data-tour="periode">
            <CardHeader>
                <h2 class="text-base font-medium">Periode</h2>
            </CardHeader>
            <CardContent>
                <p v-if="!periods.length" class="text-sm text-muted-foreground">Belum ada periode yang disusun.</p>
                <ul v-else class="flex flex-col gap-1">
                    <li v-for="one in periods" :key="one.period">
                        <Link
                            :href="payrollRoutes.cutoff(one.period)"
                            class="flex items-center justify-between gap-2 rounded-md px-2 py-1.5 text-sm hover:bg-muted"
                            :aria-current="one.period === month ? 'page' : undefined"
                        >
                            {{ spokenMonth(one.period) }}
                            <Badge variant="outline" class="shrink-0">{{ stateLabels[one.state] }}</Badge>
                        </Link>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
