<script setup lang="ts">
import { HandCoinsIcon, SendIcon } from '@lucide/vue';
import { computed } from 'vue';

import { describeProgress } from '@/domains/approvals';
import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDay, formatRupiah, typedRupiah } from '@/shared/lib/format';
import { useKeeping, usePolicy, useRequest } from '../../composables/useCashAdvance';
import {
    estimateOf,
    installmentLabels,
    monthOf,
    nextOf,
    percentOf,
    splitOf,
    statusLabels,
    termsOf,
} from '../../schemas/labels';
import type { Advance, Policy } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { appName } = useAppName();

const props = defineProps<{
    tenant: string;
    linked: boolean;
    advances: Advance[];
    /** What they may still borrow; null while it is not known. */
    available: number | null;
    book: Advance[];
    policy: Policy;
    outstanding: number;
    can: { keep: boolean; policy: boolean };
}>();

const { form, ask, removal, cancelling, cancel } = useRequest(props.tenant);
const keeping = useKeeping(props.tenant);
const terms = usePolicy(props.tenant, props.policy);

const estimate = computed(() =>
    estimateOf(typedRupiah(form.principal), form.tenor, props.policy.interest_bps_per_year),
);
const refused = computed(() => (removal.errors as Record<string, string | undefined>).advance);
const errorsOf = (errors: object) => errors as Record<string, string | undefined>;
const disbursing = computed(() => props.book.find((one) => one.id === keeping.disbursing.value));
const settling = computed(() => props.book.find((one) => one.id === keeping.settling.value));
const waiving = computed(() => {
    for (const one of props.book) {
        const found = one.installments.find((row) => row.id === keeping.waiving.value);
        if (found) return { who: one.who, ...found };
    }
    return undefined;
});

const guide = computed(() => ({
    id: 'cash-advance',
    tour: [
        {
            target: 'ajukan',
            title: 'Ajukan kasbon',
            text: 'Isi jumlah, lama cicilan, dan alasannya. Aturannya tertulis di atas formulir, dan yang masih bisa Anda pinjam di bawah kolom jumlah.',
        },
        {
            target: 'riwayat',
            title: 'Kasbon Anda',
            text: 'Tampil sampai mana persetujuannya, jadwal cicilan, dan sisa yang masih harus dibayar.',
        },
        {
            target: 'semua',
            title: 'Semua kasbon',
            text: 'Kasbon seluruh karyawan. Finance mencairkan yang disetujui, melunasi lebih awal, dan menangani cicilan yang gagal dipotong.',
        },
        {
            target: 'aturan',
            title: 'Aturan kasbon',
            text: 'Batas jumlah, lama cicilan, masa kerja, dan batas potongan dari gaji periode.',
        },
    ],
    steps: [
        'Atasan Anda memutuskan. Kasbon yang disetujui dicairkan Finance, lalu cicilan mulai bulan berikutnya lewat payroll.',
        'Batas kasbon berlaku untuk semuanya sekaligus: sisa pokok kasbon yang menunggu, disetujui, atau sedang dicicil ditambah pengajuan baru tidak boleh melewatinya. Diperiksa saat mengajukan dan saat menyetujui.',
        props.policy.interest_bps_per_year > 0
            ? `Kasbon berbunga ${percentOf(props.policy.interest_bps_per_year)} per tahun, flat: bunga seluruh tenor dibagi rata ke cicilan. Bunga yang berlaku adalah yang tertulis saat kasbon dicairkan. Cicilan sama besar, sisa pembagian ada di cicilan terakhir.`
            : 'Kasbon tidak berbunga. Cicilan sama besar, sisa pembagian ada di cicilan terakhir.',
        'Dilunasi lebih awal: yang dibayar sisa pokok ditambah bunga cicilan yang sudah jatuh tempo; bunga cicilan berikutnya tidak ditagih.',
        'Selama kasbon belum lunas, Anda tidak bisa mengajukan lagi sebanyak batas kasbon terbuka.',
        ...(props.can.keep
            ? [
                  'Isi tanggal dan nomor referensi pencairan agar jadwal cicilan terbentuk.',
                  'Cicilan yang melebihi batas potongan gagal dipotong utuh; geser ke akhir jadwal atau bebaskan dengan alasan.',
              ]
            : []),
    ],
}));

const statusVariant = (status: Advance['status']) =>
    status === 'approved' || status === 'active' || status === 'settled' ? 'default' : 'outline';
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Kasbon"
        description="Pinjaman dari perusahaan yang dipotong dari gaji tiap bulan."
    />

    <Notice v-if="!linked" tone="warning" class="mb-6">
        Akun Anda belum terhubung ke data karyawan yang aktif, jadi belum bisa mengajukan kasbon. Hubungi HR.
    </Notice>
    <Notice v-if="refused" tone="danger" class="mb-6">{{ refused }}</Notice>

    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
        <Card data-tour="ajukan">
            <CardHeader>
                <h2 class="text-base font-medium">Ajukan kasbon</h2>
                <CardDescription>{{ termsOf(policy) }}</CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="ask">
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="ca-principal"
                            v-slot="field"
                            label="Jumlah (Rp)"
                            :hint="available === null ? undefined : `Masih bisa dipinjam: ${formatRupiah(available)}.`"
                            :error="form.errors.principal"
                            required
                        >
                            <Input
                                id="ca-principal"
                                v-model="form.principal"
                                inputmode="numeric"
                                placeholder="3000000"
                                autocomplete="off"
                                :disabled="!linked"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="ca-tenor"
                            v-slot="field"
                            label="Lama cicilan (bulan)"
                            :hint="`Paling lama ${policy.max_tenor} bulan.`"
                            :error="form.errors.tenor"
                            required
                        >
                            <Input
                                id="ca-tenor"
                                v-model="form.tenor"
                                inputmode="numeric"
                                placeholder="6"
                                autocomplete="off"
                                :disabled="!linked"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <p v-if="estimate" class="text-sm text-muted-foreground" data-testid="estimate">
                        Perkiraan bunga {{ formatRupiah(estimate.interest) }} ({{
                            percentOf(policy.interest_bps_per_year)
                        }}
                        per tahun, flat). Total {{ formatRupiah(estimate.total) }}, sekitar
                        {{ formatRupiah(estimate.each) }} sebulan. Bunga yang berlaku adalah yang tertulis saat
                        dicairkan.
                    </p>
                    <FormField id="ca-reason" v-slot="field" label="Alasan" :error="form.errors.reason" required>
                        <Textarea
                            id="ca-reason"
                            v-model="form.reason"
                            maxlength="500"
                            :disabled="!linked"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="self-start" :disabled="!linked || form.processing">
                        <SendIcon aria-hidden="true" />
                        {{ form.processing ? 'Mengirim…' : 'Ajukan' }}
                    </Button>
                </form>
            </CardContent>
        </Card>

        <Card data-tour="riwayat">
            <CardHeader>
                <h2 class="text-base font-medium">Kasbon Anda</h2>
            </CardHeader>
            <CardContent>
                <Empty v-if="!advances.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><HandCoinsIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada kasbon</EmptyTitle>
                        <EmptyDescription>Kasbon yang Anda ajukan tampil di sini.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <ul v-else class="divide-y">
                    <li v-for="one in advances" :key="one.id" class="flex flex-col gap-1 py-3 first:pt-0">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <p class="font-medium">{{ formatRupiah(one.principal) }} · {{ one.tenor }} bulan</p>
                            <Badge :variant="statusVariant(one.status)">{{ statusLabels[one.status] }}</Badge>
                        </div>
                        <p class="text-sm break-words">{{ one.reason }}</p>
                        <p v-if="nextOf(one.status, one.installments)" class="text-sm text-muted-foreground">
                            {{ nextOf(one.status, one.installments) }}
                        </p>
                        <p v-if="one.disbursed_on" class="text-sm text-muted-foreground">
                            Dicairkan {{ formatDay(one.disbursed_on) }} · Sudah dipotong {{ formatRupiah(one.taken) }} ·
                            Sisa {{ formatRupiah(one.remaining) }}
                        </p>
                        <p v-if="one.disbursed_on && one.interest_total > 0" class="text-sm text-muted-foreground">
                            Bunga {{ percentOf(one.interest_bps) }} per tahun, flat:
                            {{ formatRupiah(one.interest_total) }}
                            seluruhnya.
                        </p>
                        <p v-if="one.payoff !== null && one.interest_total > 0" class="text-sm text-muted-foreground">
                            Dilunasi hari ini: {{ formatRupiah(one.payoff) }}; bunga
                            {{ formatRupiah(one.interest_spared ?? 0) }}
                            tidak ditagih.
                        </p>
                        <p
                            v-if="one.progress && (one.status === 'pending' || one.progress.note)"
                            class="text-sm break-words text-muted-foreground"
                        >
                            {{ describeProgress(one.progress) }}
                        </p>
                        <ul v-if="one.installments.length" class="mt-1 divide-y text-sm">
                            <li
                                v-for="row in one.installments"
                                :key="row.id"
                                class="flex flex-wrap justify-between gap-2 py-1"
                            >
                                <span>{{ monthOf(row.period) }}</span>
                                <span class="text-muted-foreground">
                                    {{ splitOf(row) }} · {{ installmentLabels[row.status] }}
                                </span>
                            </li>
                        </ul>
                        <div>
                            <ConfirmDialog
                                v-if="one.status === 'pending'"
                                :open="cancelling === one.id"
                                title="Batalkan kasbon ini?"
                                description="Penyetuju tidak perlu memutuskannya lagi."
                                confirm-label="Batalkan kasbon"
                                :processing="removal.processing"
                                destructive
                                @update:open="cancelling = $event ? one.id : null"
                                @confirm="cancel(one.id)"
                            >
                                <template #trigger>
                                    <Button size="sm" variant="outline">Batalkan</Button>
                                </template>
                            </ConfirmDialog>
                        </div>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>

    <div v-if="can.keep" class="mt-6 grid items-start gap-6 xl:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <Card data-tour="semua">
            <CardHeader>
                <h2 class="text-base font-medium">Semua kasbon</h2>
                <CardDescription>Belum tertagih seluruhnya: {{ formatRupiah(outstanding) }}.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!book.length" class="text-sm text-muted-foreground">Belum ada kasbon.</p>
                <ul v-else class="divide-y">
                    <li v-for="one in book" :key="one.id" class="flex flex-col gap-2 py-3 first:pt-0">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <p class="font-medium">
                                {{ one.who }} · {{ formatRupiah(one.principal) }} · {{ one.tenor }} bulan
                            </p>
                            <Badge :variant="statusVariant(one.status)">{{ statusLabels[one.status] }}</Badge>
                        </div>
                        <p v-if="one.status === 'active'" class="text-sm text-muted-foreground">
                            Sudah dipotong {{ formatRupiah(one.taken) }} · Sisa {{ formatRupiah(one.remaining) }}
                        </p>
                        <div
                            v-for="row in one.installments.filter((item) => item.status === 'failed')"
                            :key="row.id"
                            class="flex flex-wrap items-center justify-between gap-2 rounded-md border border-destructive/40 p-2 text-sm"
                        >
                            <span> {{ monthOf(row.period) }} · {{ formatRupiah(row.amount) }} gagal dipotong </span>
                            <span class="flex gap-2">
                                <ConfirmDialog
                                    :open="keeping.postponing.value === row.id"
                                    title="Geser cicilan ini?"
                                    description="Cicilan pindah ke bulan setelah cicilan terakhir, jumlahnya tetap."
                                    confirm-label="Geser"
                                    :processing="keeping.postponement.processing"
                                    @update:open="keeping.postponing.value = $event ? row.id : null"
                                    @confirm="keeping.postpone(row.id)"
                                >
                                    <template #trigger>
                                        <Button size="sm" variant="outline">Geser</Button>
                                    </template>
                                </ConfirmDialog>
                                <Button size="sm" variant="outline" @click="keeping.waiving.value = row.id">
                                    Bebaskan
                                </Button>
                            </span>
                        </div>
                        <div class="flex flex-wrap gap-2">
                            <Button
                                v-if="one.status === 'approved'"
                                size="sm"
                                variant="outline"
                                @click="keeping.disbursing.value = one.id"
                            >
                                Cairkan
                            </Button>
                            <Button
                                v-if="one.status === 'active'"
                                size="sm"
                                variant="outline"
                                @click="keeping.settling.value = one.id"
                            >
                                Lunasi
                            </Button>
                        </div>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card v-if="can.policy" data-tour="aturan">
            <CardHeader>
                <h2 class="text-base font-medium">Aturan kasbon</h2>
                <CardDescription>
                    Berlaku untuk pengajuan berikutnya; batas jumlah juga diperiksa saat menyetujui.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="terms.save">
                    <FormField
                        id="pol-ceiling"
                        v-slot="field"
                        label="Batas (kali gaji pokok + tunjangan tetap)"
                        :error="terms.form.errors.ceiling_months"
                    >
                        <Input
                            id="pol-ceiling"
                            v-model="terms.form.ceiling_months"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="pol-tenor"
                        v-slot="field"
                        label="Cicilan paling lama (bulan)"
                        :error="terms.form.errors.max_tenor"
                    >
                        <Input
                            id="pol-tenor"
                            v-model="terms.form.max_tenor"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="pol-open"
                        v-slot="field"
                        label="Kasbon terbuka per orang"
                        :error="terms.form.errors.max_open"
                    >
                        <Input
                            id="pol-open"
                            v-model="terms.form.max_open"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="pol-service"
                        v-slot="field"
                        label="Masa kerja minimal (bulan)"
                        :error="terms.form.errors.min_service_months"
                    >
                        <Input
                            id="pol-service"
                            v-model="terms.form.min_service_months"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="pol-percent"
                        v-slot="field"
                        label="Potongan paling banyak (% gaji periode)"
                        :error="terms.form.errors.deduction_percent"
                    >
                        <Input
                            id="pol-percent"
                            v-model="terms.form.deduction_percent"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="pol-interest"
                        v-slot="field"
                        label="Bunga per tahun (%)"
                        hint="Bunga flat dari pokok, dibagi rata ke cicilan. Isi 0 bila tanpa bunga. Berlaku untuk kasbon yang dicairkan sesudahnya."
                        :error="errorsOf(terms.form.errors).interest_bps_per_year"
                    >
                        <Input
                            id="pol-interest"
                            v-model="terms.form.interest_percent"
                            inputmode="decimal"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="pol-interest-max"
                        v-slot="field"
                        label="Batas bunga per tahun (%)"
                        hint="Bunga tidak bisa diatur di atas ini, supaya salah ketik tidak menjadi bunga mencekik. Paling tinggi 100."
                        :error="errorsOf(terms.form.errors).max_interest_bps"
                    >
                        <Input
                            id="pol-interest-max"
                            v-model="terms.form.max_interest_percent"
                            inputmode="decimal"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Notice tone="warning">
                        Pinjaman dengan bunga di bawah bunga pasar dapat dianggap tunjangan kena pajak bagi karyawan.
                        {{ appName }} tidak menghitung pajaknya; konsultasikan dengan konsultan pajak perusahaan.
                    </Notice>
                    <Button type="submit" class="self-start" :disabled="terms.form.processing">Simpan aturan</Button>
                </form>
            </CardContent>
        </Card>
    </div>

    <Dialog
        :open="keeping.disbursing.value !== null"
        @update:open="keeping.disbursing.value = $event ? keeping.disbursing.value : null"
    >
        <DialogContent>
            <DialogHeader>
                <DialogTitle>Cairkan kasbon</DialogTitle>
                <DialogDescription>
                    {{ disbursing ? `${disbursing.who}: ${formatRupiah(disbursing.principal)}.` : '' }}
                    Cicilan pertama jatuh di bulan setelah tanggal pencairan.
                </DialogDescription>
            </DialogHeader>
            <form
                novalidate
                class="flex flex-col gap-4"
                @submit.prevent="keeping.disbursing.value !== null && keeping.disburse(keeping.disbursing.value)"
            >
                <FormField
                    id="dis-on"
                    v-slot="field"
                    label="Tanggal pencairan"
                    :error="keeping.disbursal.errors.on"
                    required
                >
                    <DatePicker
                        id="dis-on"
                        v-model="keeping.disbursal.on"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="dis-ref"
                    v-slot="field"
                    label="Referensi pencairan"
                    :error="keeping.disbursal.errors.reference"
                    required
                >
                    <Input
                        id="dis-ref"
                        v-model="keeping.disbursal.reference"
                        maxlength="100"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="submit" :disabled="keeping.disbursal.processing">Cairkan</Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>

    <Dialog
        :open="keeping.settling.value !== null"
        @update:open="keeping.settling.value = $event ? keeping.settling.value : null"
    >
        <DialogContent>
            <DialogHeader>
                <DialogTitle>Lunasi kasbon</DialogTitle>
                <DialogDescription>
                    {{
                        settling
                            ? `${settling.who}: ${formatRupiah(settling.payoff ?? settling.remaining)} harus dibayar hari ini.`
                            : ''
                    }}
                    <template v-if="settling && settling.interest_total > 0">
                        Itu sisa pokok ditambah bunga cicilan yang sudah jatuh tempo; bunga
                        {{ formatRupiah(settling.interest_spared ?? 0) }} dari cicilan berikutnya dibebaskan.
                    </template>
                    Catat nomor bukti pelunasannya. Sisa cicilan dianggap lunas.
                </DialogDescription>
            </DialogHeader>
            <form
                novalidate
                class="flex flex-col gap-4"
                @submit.prevent="keeping.settling.value !== null && keeping.settle(keeping.settling.value)"
            >
                <FormField
                    id="set-ref"
                    v-slot="field"
                    label="Referensi pelunasan"
                    :error="keeping.settlement.errors.reference"
                    required
                >
                    <Input
                        id="set-ref"
                        v-model="keeping.settlement.reference"
                        maxlength="100"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="submit" :disabled="keeping.settlement.processing">Lunasi</Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>

    <Dialog
        :open="keeping.waiving.value !== null"
        @update:open="keeping.waiving.value = $event ? keeping.waiving.value : null"
    >
        <DialogContent>
            <DialogHeader>
                <DialogTitle>Bebaskan cicilan</DialogTitle>
                <DialogDescription>
                    {{ waiving ? `${waiving.who}: ${monthOf(waiving.period)}, ${formatRupiah(waiving.amount)}.` : '' }}
                    Cicilan ini tidak ditagih lagi. Tulis alasannya.
                </DialogDescription>
            </DialogHeader>
            <form
                novalidate
                class="flex flex-col gap-4"
                @submit.prevent="keeping.waiving.value !== null && keeping.waive(keeping.waiving.value)"
            >
                <FormField id="wa-reason" v-slot="field" label="Alasan" :error="keeping.waiver.errors.reason" required>
                    <Textarea
                        id="wa-reason"
                        v-model="keeping.waiver.reason"
                        maxlength="200"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <p v-if="errorsOf(keeping.waiver.errors).installment" class="text-sm text-destructive">
                    {{ errorsOf(keeping.waiver.errors).installment }}
                </p>
                <DialogFooter>
                    <Button type="submit" :disabled="keeping.waiver.processing">Bebaskan</Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
