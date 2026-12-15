<script setup lang="ts">
import { ClockIcon, SendIcon } from '@lucide/vue';
import { usePage } from '@inertiajs/vue3';
import { computed } from 'vue';

import { describeProgress, stateLabels } from '@/domains/approvals';
import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDay } from '@/shared/lib/format';
import OvertimeSummaryCard from '../../components/OvertimeSummary.vue';
import { useOvertime } from '../../composables/useOvertime';
import { flagLabels, hours, worth } from '../../schemas/labels';
import type { OvertimeLine, OvertimeSummary } from '../../types';

const props = defineProps<{
    tenant: string;
    linked: boolean;
    exempt: boolean;
    requests: OvertimeLine[];
    book: OvertimeLine[];
    exempt_from_level: number | null;
    month: string;
    summary: OvertimeSummary | null;
    can: { manage: boolean };
}>();

const { form, ask, removal, cancelling, cancel, rules, saveRules } = useOvertime(props.tenant, props.exempt_from_level);
const closed = computed(() => !props.linked || props.exempt);
const refused = computed(() => (removal.errors as Record<string, string | undefined>).request);

const page = usePage();

const guide = computed(() => ({
    id: 'lembur',
    tour: [
        {
            target: 'ajukan',
            title: 'Ajukan lembur',
            text: 'Isi tanggal jam lembur dimulai, jam mulai, dan jam selesai. Di hari kerja paling lama 4 jam sehari.',
        },
        {
            target: 'riwayat',
            title: 'Pengajuan Anda',
            text: 'Setelah disetujui dan dikerjakan, tampil jam yang dibayar menurut absensi.',
        },
        {
            target: 'semua',
            title: 'Semua pengajuan',
            text: 'Lembur seluruh karyawan, dengan tanda bila absensi tidak bisa mengonfirmasi.',
        },
        {
            target: 'ringkasan',
            title: 'Ringkasan bulanan',
            text: 'Jam lembur per orang dan departemen, serta kerja melebihi shift yang belum diajukan.',
        },
        {
            target: 'aturan',
            title: 'Siapa yang tidak dibayar lembur',
            text: 'Isi level jabatan bila jabatan tinggi tidak menerima upah lembur.',
        },
    ],
    steps: [
        'Ajukan lembur paling lambat 7 hari setelah tanggalnya. Atasan Anda memutuskan.',
        'Batas hari kerja: 4 jam sehari dan 18 jam seminggu (PP 35/2021).',
        'Lembur di luar jam shift. Sesudah shift malam, isi tanggal pagi hari saat lembur dimulai.',
        'Yang dibayar hanya jam yang juga tercatat di absensi: tanpa absen tidak dibayar. Lupa absen? Ajukan koreksi absensi.',
        ...(props.can.manage
            ? [
                  'Periksa lembur bertanda Tanpa absen sebelum menjalankan simulasi payroll.',
                  'Di Ringkasan jam lembur, pilih bulannya. Kerja melebihi shift tanpa pengajuan perlu ditanyakan ke atasannya.',
              ]
            : []),
    ],
}));
</script>

<template>
    <PageHeader :guide="guide" title="Lembur" description="Pengajuan lembur dan jam yang dibayar." />

    <Notice v-if="!linked" tone="warning" class="mb-6">
        Akun Anda belum terhubung ke data karyawan yang aktif, jadi belum bisa mengajukan lembur. Hubungi HR.
    </Notice>
    <Notice v-else-if="exempt" tone="info" class="mb-6">
        Jabatan Anda tidak termasuk penerima upah lembur, sesuai aturan perusahaan.
    </Notice>
    <Notice v-if="refused" tone="danger" class="mb-6">{{ refused }}</Notice>

    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
        <Card data-tour="ajukan">
            <CardHeader>
                <h2 class="text-base font-medium">Ajukan lembur</h2>
                <CardDescription
                    >Jam selesai yang lebih awal dari jam mulai berarti lewat tengah malam.</CardDescription
                >
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="ask">
                    <FormField id="ot-date" v-slot="field" label="Tanggal" :error="form.errors.work_date" required>
                        <DatePicker
                            id="ot-date"
                            v-model="form.work_date"
                            :disabled="closed"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="ot-starts"
                            v-slot="field"
                            label="Jam mulai"
                            hint="Format JJ:MM."
                            :error="form.errors.starts"
                            required
                        >
                            <Input
                                id="ot-starts"
                                v-model="form.starts"
                                inputmode="numeric"
                                placeholder="17:00"
                                autocomplete="off"
                                :disabled="closed"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField id="ot-ends" v-slot="field" label="Jam selesai" :error="form.errors.ends" required>
                            <Input
                                id="ot-ends"
                                v-model="form.ends"
                                inputmode="numeric"
                                placeholder="20:00"
                                autocomplete="off"
                                :disabled="closed"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <FormField id="ot-reason" v-slot="field" label="Pekerjaan" :error="form.errors.reason" required>
                        <Textarea
                            id="ot-reason"
                            v-model="form.reason"
                            maxlength="500"
                            :disabled="closed"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="self-start" :disabled="closed || form.processing">
                        <SendIcon aria-hidden="true" />
                        {{ form.processing ? 'Mengirim…' : 'Ajukan' }}
                    </Button>
                </form>
            </CardContent>
        </Card>

        <Card data-tour="riwayat">
            <CardHeader>
                <h2 class="text-base font-medium">Pengajuan Anda</h2>
            </CardHeader>
            <CardContent>
                <Empty v-if="!requests.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><ClockIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada pengajuan</EmptyTitle>
                        <EmptyDescription>Lembur yang Anda ajukan tampil di sini.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <ul v-else class="divide-y">
                    <li v-for="one in requests" :key="one.id" class="flex flex-col gap-1 py-3 first:pt-0">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <p class="font-medium">
                                {{ formatDay(one.work_date) }} · {{ one.starts }}–{{ one.ends }} ({{
                                    hours(one.minutes)
                                }})
                            </p>
                            <Badge :variant="one.status === 'approved' ? 'default' : 'outline'">
                                {{ stateLabels[one.status] }}
                            </Badge>
                        </div>
                        <p class="text-sm break-words">{{ one.reason }}</p>
                        <p v-if="worth(one)" class="text-sm text-muted-foreground">{{ worth(one) }}</p>
                        <p
                            v-if="one.progress && (one.status === 'pending' || one.progress.note)"
                            class="text-sm break-words text-muted-foreground"
                        >
                            {{ describeProgress(one.progress) }}
                        </p>
                        <div class="flex flex-wrap items-center gap-2">
                            <Badge v-if="one.flag" variant="secondary">{{ flagLabels[one.flag] }}</Badge>
                            <ConfirmDialog
                                v-if="one.status === 'pending'"
                                :open="cancelling === one.id"
                                title="Batalkan pengajuan ini?"
                                description="Penyetuju tidak perlu memutuskannya lagi."
                                confirm-label="Batalkan pengajuan"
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

    <div v-if="can.manage" class="mt-6 grid items-start gap-6 xl:grid-cols-[minmax(0,3fr)_minmax(0,1fr)]">
        <Card data-tour="semua">
            <CardHeader>
                <h2 class="text-base font-medium">Semua pengajuan</h2>
                <CardDescription>Dari 90 hari ke belakang.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!book.length" class="text-sm text-muted-foreground">Belum ada pengajuan lembur.</p>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Karyawan</TableHead>
                            <TableHead>Waktu</TableHead>
                            <TableHead>Status</TableHead>
                            <TableHead>Dibayar</TableHead>
                            <TableHead><span class="sr-only">Tindakan</span></TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="one in book" :key="one.id">
                            <TableCell>{{ one.who }}</TableCell>
                            <TableCell>
                                {{ formatDay(one.work_date) }}
                                <span class="block text-xs text-muted-foreground">
                                    {{ one.starts }}–{{ one.ends }}
                                </span>
                            </TableCell>
                            <TableCell>
                                <Badge :variant="one.status === 'approved' ? 'default' : 'outline'">
                                    {{ stateLabels[one.status] }}
                                </Badge>
                            </TableCell>
                            <TableCell>
                                <span v-if="one.paid_minutes !== null">{{ hours(one.paid_minutes) }}</span>
                                <Badge v-if="one.flag" variant="secondary" class="ml-2">
                                    {{ flagLabels[one.flag] }}
                                </Badge>
                            </TableCell>
                            <TableCell class="text-right">
                                <ConfirmDialog
                                    v-if="one.status === 'approved'"
                                    :open="cancelling === -one.id"
                                    title="Batalkan lembur yang sudah disetujui?"
                                    :description="`Lembur ${one.who} tidak akan dibayar.`"
                                    confirm-label="Batalkan lembur"
                                    :processing="removal.processing"
                                    destructive
                                    @update:open="cancelling = $event ? -one.id : null"
                                    @confirm="cancel(one.id)"
                                >
                                    <template #trigger>
                                        <Button size="sm" variant="outline">Batalkan</Button>
                                    </template>
                                </ConfirmDialog>
                            </TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>

        <Card v-if="!page.props.auth.restricted" data-tour="aturan">
            <CardHeader>
                <h2 class="text-base font-medium">Aturan lembur</h2>
                <CardDescription
                    >PP 35/2021 pasal 27 membolehkan golongan jabatan tertentu dikecualikan.</CardDescription
                >
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="saveRules">
                    <FormField
                        id="ot-exempt"
                        v-slot="field"
                        label="Tanpa upah lembur mulai level"
                        hint="Level jabatan 1–20. Kosongkan bila semua dibayar."
                        :error="rules.errors.exempt_from_level"
                    >
                        <Input
                            id="ot-exempt"
                            v-model="rules.exempt_from_level"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" variant="outline" class="self-start" :disabled="rules.processing">
                        Simpan aturan
                    </Button>
                </form>
            </CardContent>
        </Card>
    </div>

    <div v-if="summary" data-tour="ringkasan" class="mt-6">
        <OvertimeSummaryCard :month="month" :summary="summary" />
    </div>
</template>
