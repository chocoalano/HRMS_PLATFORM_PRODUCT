<script setup lang="ts">
import { PencilIcon, ReceiptIcon, ScanTextIcon, SendIcon } from '@lucide/vue';
import { computed } from 'vue';

import { describeProgress } from '@/domains/approvals';
import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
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
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDay, formatRupiah } from '@/shared/lib/format';
import { reimbursementRoutes } from '../../api/routes';
import { useCategories, useClaim, usePayment, useReading } from '../../composables/useReimbursement';
import {
    agreedLessOf,
    limitsOf,
    payoutOf,
    proposalOf,
    readingOf,
    statusLabels,
    withoutReading,
    worthOf,
} from '../../schemas/labels';
import type { Category, Claim } from '../../types';

const props = defineProps<{
    tenant: string;
    linked: boolean;
    claims: Claim[];
    book: Claim[];
    categories: Category[];
    can: { manage: boolean };
    /** That the company has switched the receipt reader on. */
    reader_on?: boolean;
}>();

const { form, ask, removal, cancelling, cancel } = useClaim(props.tenant);
const payment = usePayment(props.tenant);
const receipt = useReading(props.tenant, () => form.receipt);

function applyReading() {
    const proposal = receipt.reading.value;
    if (!proposal) return;
    Object.assign(form, proposalOf(proposal));
    receipt.dismiss();
}
const kinds = useCategories(props.tenant);

const offered = computed(() =>
    props.categories.filter((one) => !one.archived).map((one) => ({ value: String(one.id), label: one.name })),
);
// Without a first line, nothing chosen is an empty box that shows nobody what it is for.
const choices = computed(() => [{ value: '', label: 'Pilih kategori' }, ...offered.value]);
const chosen = computed(() => props.categories.find((one) => String(one.id) === form.category_id));
const refused = computed(() => (removal.errors as Record<string, string | undefined>).claim);
const payingClaim = computed(() => props.book.find((one) => one.id === payment.paying.value));

const guide = computed(() => ({
    id: 'reimbursement',
    tour: [
        {
            target: 'ajukan',
            title: 'Ajukan klaim',
            text: 'Pilih kategori, isi jumlah dan tanggal pengeluaran, lalu lampirkan struknya bila diminta.',
        },
        ...(props.reader_on
            ? [
                  {
                      target: 'baca',
                      title: 'Baca struk',
                      text: 'Pilih struk lalu baca: jumlah, tanggal, dan tokonya diusulkan untuk formulir. Anda yang memutuskan memakainya.',
                  },
              ]
            : []),
        {
            target: 'riwayat',
            title: 'Klaim Anda',
            text: 'Tampil sampai mana persetujuannya, dan kapan klaim yang disetujui dibayar.',
        },
        {
            target: 'semua',
            title: 'Semua klaim',
            text: 'Klaim seluruh karyawan setahun terakhir. Klaim yang disetujui bisa ditandai dibayar bila tidak lewat payroll.',
        },
        {
            target: 'kategori',
            title: 'Kategori dan batasnya',
            text: 'Atur jenis pengeluaran, batas per klaim, per bulan, dan per tahun, serta apakah struk wajib.',
        },
    ],
    steps: [
        'Ajukan klaim paling lambat 60 hari setelah pengeluaran. Atasan Anda memutuskan.',
        'Klaim yang menunggu ikut dihitung dalam batas bulanan dan tahunan kategorinya.',
        'Struk yang sama atau klaim yang sama persis tidak bisa diajukan dua kali.',
        ...(props.reader_on
            ? [
                  'Baca struk mengirim berkas struk ke penyedia pembaca yang dipilih perusahaan. Hasilnya hanya usulan; bila total struk selisih lebih dari 1% dari jumlah klaim, penyetuju melihat peringatan.',
              ]
            : []),
        'Penyetuju boleh menyetujui jumlah yang lebih kecil dengan alasan; yang dibayar dan dihitung dalam batas adalah jumlah yang disetujui.',
        'Klaim yang disetujui dibayar lewat payroll, kecuali HR menandainya sudah dibayar langsung.',
        ...(props.can.manage
            ? [
                  'Buat kategori lebih dulu; tanpa kategori tidak ada yang bisa mengajukan klaim.',
                  'Isi nomor referensi pembayaran saat menandai klaim dibayar langsung.',
              ]
            : []),
    ],
}));

const statusVariant = (status: Claim['status']) => (status === 'approved' || status === 'paid' ? 'default' : 'outline');
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Reimbursement"
        description="Klaim pengeluaran untuk perusahaan dan pembayarannya."
    />

    <Notice v-if="!linked" tone="warning" class="mb-6">
        Akun Anda belum terhubung ke data karyawan yang aktif, jadi belum bisa mengajukan klaim. Hubungi HR.
    </Notice>
    <Notice v-else-if="!offered.length" tone="info" class="mb-6">
        Belum ada kategori reimbursement. Hubungi HR untuk menambahkannya.
    </Notice>
    <Notice v-if="refused" tone="danger" class="mb-6">{{ refused }}</Notice>

    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
        <Card data-tour="ajukan">
            <CardHeader>
                <h2 class="text-base font-medium">Ajukan klaim</h2>
                <CardDescription>Jumlah dalam rupiah penuh, tanpa titik atau koma.</CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="ask">
                    <FormField
                        id="rb-category"
                        v-slot="field"
                        label="Kategori"
                        :hint="chosen ? limitsOf(chosen) : undefined"
                        :error="form.errors.category_id"
                        required
                    >
                        <OptionSelect
                            id="rb-category"
                            v-model="form.category_id"
                            :options="choices"
                            class="w-full"
                            :disabled="!linked"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="rb-amount"
                            v-slot="field"
                            label="Jumlah (Rp)"
                            :error="form.errors.amount"
                            required
                        >
                            <Input
                                id="rb-amount"
                                v-model="form.amount"
                                inputmode="numeric"
                                placeholder="250000"
                                autocomplete="off"
                                :disabled="!linked"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="rb-date"
                            v-slot="field"
                            label="Tanggal pengeluaran"
                            :error="form.errors.expense_date"
                            required
                        >
                            <DatePicker
                                id="rb-date"
                                v-model="form.expense_date"
                                :disabled="!linked"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <FormField
                        id="rb-description"
                        v-slot="field"
                        label="Keterangan"
                        :error="form.errors.description"
                        required
                    >
                        <Textarea
                            id="rb-description"
                            v-model="form.description"
                            maxlength="500"
                            :disabled="!linked"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="rb-receipt"
                        v-slot="field"
                        label="Struk"
                        :hint="`PDF, JPG, atau PNG, paling besar 5 MB.${chosen?.needs_receipt ? ' Wajib untuk kategori ini.' : ''} Hanya Anda, penyetuju, dan HR yang bisa membukanya.`"
                        :error="form.errors.receipt"
                        :required="chosen?.needs_receipt"
                    >
                        <FilePicker
                            id="rb-receipt"
                            v-model="form.receipt"
                            accept=".pdf,.jpg,.jpeg,.png"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div v-if="reader_on" class="flex flex-col gap-3" data-tour="baca">
                        <Button
                            type="button"
                            variant="outline"
                            class="self-start"
                            :disabled="!linked || !form.receipt || receipt.form.processing"
                            @click="receipt.read"
                        >
                            <ScanTextIcon aria-hidden="true" />
                            {{ receipt.form.processing ? 'Membaca struk…' : 'Baca struk' }}
                        </Button>
                        <Notice v-if="receipt.form.errors.receipt" tone="danger">
                            {{ receipt.form.errors.receipt }}
                        </Notice>
                        <Notice v-else-if="receipt.reading.value && withoutReading(receipt.reading.value)" tone="info">
                            {{ withoutReading(receipt.reading.value) }}
                        </Notice>
                        <Notice v-else-if="receipt.reading.value" tone="info">
                            <p class="font-medium">Usulan dari pembaca struk</p>
                            <p>{{ readingOf(receipt.reading.value) }}</p>
                            <p class="text-sm">
                                Ini perkiraan mesin, bukan fakta. Periksa dulu sebelum dipakai; penyetuju tetap
                                memeriksa strukmu.
                            </p>
                            <div class="mt-2 flex gap-2">
                                <Button type="button" size="sm" @click="applyReading">Pakai usulan</Button>
                                <Button type="button" size="sm" variant="outline" @click="receipt.dismiss">
                                    Abaikan
                                </Button>
                            </div>
                        </Notice>
                    </div>
                    <Button type="submit" class="self-start" :disabled="!linked || form.processing">
                        <SendIcon aria-hidden="true" />
                        {{ form.processing ? 'Mengirim…' : 'Ajukan' }}
                    </Button>
                </form>
            </CardContent>
        </Card>

        <Card data-tour="riwayat">
            <CardHeader>
                <h2 class="text-base font-medium">Klaim Anda</h2>
            </CardHeader>
            <CardContent>
                <Empty v-if="!claims.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><ReceiptIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada klaim</EmptyTitle>
                        <EmptyDescription>Klaim yang Anda ajukan tampil di sini.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <ul v-else class="divide-y">
                    <li v-for="one in claims" :key="one.id" class="flex flex-col gap-1 py-3 first:pt-0">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <p class="font-medium">{{ one.category }} · {{ formatRupiah(one.amount) }}</p>
                            <Badge :variant="statusVariant(one.status)">{{ statusLabels[one.status] }}</Badge>
                        </div>
                        <p class="text-sm text-muted-foreground">{{ formatDay(one.expense_date) }}</p>
                        <p v-if="agreedLessOf(one)" class="text-sm font-medium">
                            {{ agreedLessOf(one) }}
                            <span v-if="one.approval_note" class="font-normal text-muted-foreground">
                                · {{ one.approval_note }}
                            </span>
                        </p>
                        <p class="text-sm break-words">{{ one.description }}</p>
                        <p v-if="payoutOf(one.status, one.in_payroll)" class="text-sm text-muted-foreground">
                            {{ payoutOf(one.status, one.in_payroll) }}
                        </p>
                        <p v-if="one.status === 'paid' && one.paid_ref" class="text-sm text-muted-foreground">
                            Referensi pembayaran: {{ one.paid_ref }}
                        </p>
                        <p
                            v-if="
                                one.progress && (one.status === 'pending' || (one.progress.note && !agreedLessOf(one)))
                            "
                            class="text-sm break-words text-muted-foreground"
                        >
                            {{ describeProgress(one.progress) }}
                        </p>
                        <div class="flex flex-wrap items-center gap-2">
                            <Button v-if="one.receipt" as-child variant="link" size="sm" class="px-0">
                                <a :href="reimbursementRoutes.receipt(one.id)">Struk: {{ one.receipt }}</a>
                            </Button>
                            <ConfirmDialog
                                v-if="one.status === 'pending'"
                                :open="cancelling === one.id"
                                title="Batalkan klaim ini?"
                                description="Penyetuju tidak perlu memutuskannya lagi, dan batas bulanan Anda kembali."
                                confirm-label="Batalkan klaim"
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

    <div v-if="can.manage" class="mt-6 grid items-start gap-6 xl:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <Card data-tour="semua">
            <CardHeader>
                <h2 class="text-base font-medium">Semua klaim</h2>
                <CardDescription>Dari setahun ke belakang.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!book.length" class="text-sm text-muted-foreground">Belum ada klaim.</p>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Karyawan</TableHead>
                            <TableHead>Klaim</TableHead>
                            <TableHead>Status</TableHead>
                            <TableHead><span class="sr-only">Tindakan</span></TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in book" :key="one.id">
                            <TableCell>{{ one.who }}</TableCell>
                            <TableCell>
                                {{ one.category }} · {{ formatRupiah(worthOf(one)) }}
                                <span v-if="agreedLessOf(one)" class="block text-xs text-muted-foreground">
                                    {{ agreedLessOf(one) }}
                                </span>
                                <span class="block text-xs text-muted-foreground">
                                    {{ formatDay(one.expense_date) }}
                                </span>
                            </TableCell>
                            <TableCell>
                                <Badge :variant="statusVariant(one.status)">{{ statusLabels[one.status] }}</Badge>
                                <span v-if="one.in_payroll" class="block text-xs text-muted-foreground">
                                    Di periode payroll
                                </span>
                            </TableCell>
                            <TableCell class="text-right">
                                <Button
                                    v-if="one.status === 'approved' && !one.in_payroll"
                                    size="sm"
                                    variant="outline"
                                    @click="payment.paying.value = one.id"
                                >
                                    Tandai dibayar
                                </Button>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <Card data-tour="kategori">
            <CardHeader>
                <h2 class="text-base font-medium">Kategori</h2>
                <CardDescription>Batas yang dikosongkan berarti tanpa batas.</CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-6">
                <p v-if="!categories.length" class="text-sm text-muted-foreground">Belum ada kategori.</p>
                <ul v-else class="divide-y">
                    <li
                        v-for="one in categories"
                        :key="one.id"
                        class="flex flex-wrap items-center justify-between gap-2 py-3 first:pt-0"
                    >
                        <div class="min-w-0">
                            <p class="font-medium break-words">
                                {{ one.name }}
                                <Badge v-if="one.archived" variant="secondary" class="ml-1">Diarsipkan</Badge>
                            </p>
                            <p class="text-sm text-muted-foreground">{{ limitsOf(one) }}</p>
                            <p class="text-xs text-muted-foreground">
                                {{ one.needs_receipt ? 'Struk wajib' : 'Struk tidak wajib' }}
                                · {{ one.taxable ? 'Kena pajak' : 'Tidak kena pajak' }}
                                <template v-if="one.min_service_months">
                                    · Masa kerja {{ one.min_service_months }} bulan</template
                                >
                            </p>
                        </div>
                        <div v-if="!one.archived" class="flex gap-2">
                            <Button size="sm" variant="outline" @click="kinds.edit(one)">
                                <PencilIcon aria-hidden="true" /> Ubah
                            </Button>
                            <ConfirmDialog
                                :open="kinds.archiving.value === one.id"
                                title="Arsipkan kategori ini?"
                                description="Klaim yang sudah ada tetap berjalan, tetapi kategori ini tidak bisa dipilih lagi."
                                confirm-label="Arsipkan"
                                :processing="kinds.removal.processing"
                                destructive
                                @update:open="kinds.archiving.value = $event ? one.id : null"
                                @confirm="kinds.archive(one.id)"
                            >
                                <template #trigger>
                                    <Button size="sm" variant="outline">Arsipkan</Button>
                                </template>
                            </ConfirmDialog>
                        </div>
                    </li>
                </ul>

                <form novalidate class="flex flex-col gap-4 border-t pt-4" @submit.prevent="kinds.save">
                    <h3 class="text-sm font-medium">
                        {{ kinds.editing.value === null ? 'Kategori baru' : 'Ubah kategori' }}
                    </h3>
                    <FormField id="cat-name" v-slot="field" label="Nama" :error="kinds.form.errors.name" required>
                        <Input
                            id="cat-name"
                            v-model="kinds.form.name"
                            maxlength="80"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="grid gap-4 sm:grid-cols-3">
                        <FormField id="cat-claim" v-slot="field" label="Per klaim" :error="kinds.form.errors.per_claim">
                            <Input
                                id="cat-claim"
                                v-model="kinds.form.per_claim"
                                inputmode="numeric"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField id="cat-month" v-slot="field" label="Per bulan" :error="kinds.form.errors.per_month">
                            <Input
                                id="cat-month"
                                v-model="kinds.form.per_month"
                                inputmode="numeric"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField id="cat-year" v-slot="field" label="Per tahun" :error="kinds.form.errors.per_year">
                            <Input
                                id="cat-year"
                                v-model="kinds.form.per_year"
                                inputmode="numeric"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <FormField
                        id="cat-months"
                        v-slot="field"
                        label="Masa kerja minimal (bulan)"
                        :error="kinds.form.errors.min_service_months"
                    >
                        <Input
                            id="cat-months"
                            v-model="kinds.form.min_service_months"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="flex items-center gap-2">
                        <Checkbox
                            id="cat-receipt"
                            :model-value="kinds.form.needs_receipt"
                            @update:model-value="kinds.form.needs_receipt = $event === true"
                        />
                        <Label for="cat-receipt">Struk wajib dilampirkan</Label>
                    </div>
                    <div class="flex items-center gap-2">
                        <Checkbox
                            id="cat-taxable"
                            :model-value="kinds.form.taxable"
                            @update:model-value="kinds.form.taxable = $event === true"
                        />
                        <Label for="cat-taxable">Kena pajak (dicatat untuk payroll)</Label>
                    </div>
                    <div class="flex flex-wrap gap-2">
                        <Button type="submit" class="self-start" :disabled="kinds.form.processing">
                            {{ kinds.editing.value === null ? 'Tambah kategori' : 'Simpan kategori' }}
                        </Button>
                        <Button v-if="kinds.editing.value !== null" type="button" variant="outline" @click="kinds.stop">
                            Batal
                        </Button>
                    </div>
                </form>
            </CardContent>
        </Card>
    </div>

    <Dialog
        :open="payment.paying.value !== null"
        @update:open="payment.paying.value = $event ? payment.paying.value : null"
    >
        <DialogContent>
            <DialogHeader>
                <DialogTitle>Tandai dibayar</DialogTitle>
                <DialogDescription>
                    {{
                        payingClaim
                            ? `${payingClaim.who}: ${payingClaim.category}, ${formatRupiah(worthOf(payingClaim))}.`
                            : ''
                    }}
                    Catat nomor transfer atau bukti pembayarannya.
                </DialogDescription>
            </DialogHeader>
            <form
                novalidate
                class="flex flex-col gap-4"
                @submit.prevent="payment.paying.value !== null && payment.pay(payment.paying.value)"
            >
                <FormField
                    id="pay-ref"
                    v-slot="field"
                    label="Referensi pembayaran"
                    :error="payment.form.errors.reference"
                    required
                >
                    <Input
                        id="pay-ref"
                        v-model="payment.form.reference"
                        maxlength="100"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <p
                    v-if="(payment.form.errors as Record<string, string | undefined>).claim"
                    class="text-sm text-destructive"
                >
                    {{ (payment.form.errors as Record<string, string | undefined>).claim }}
                </p>
                <DialogFooter>
                    <Button type="submit" :disabled="payment.form.processing">Tandai dibayar</Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
