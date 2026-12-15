<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import {
    CalendarCheckIcon,
    CalendarDaysIcon,
    PaperclipIcon,
    SendIcon,
    SettingsIcon,
    UsersRoundIcon,
} from '@lucide/vue';
import { computed, watch } from 'vue';

import { describeProgress, stateLabels } from '@/domains/approvals';
import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import Stat from '@/shared/components/layout/Stat.vue';
import Stats from '@/shared/components/layout/Stats.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDate } from '@/shared/lib/format';
import { leaveRoutes } from '../../api/routes';
import { useLeaveRequest } from '../../composables/useLeaveRequest';
import { dayCount, lengthOptions, spokenWhen } from '../../schemas/labels';
import type { Balance, LeaveRequest, LeaveType, MyCollectiveDay } from '../../types';

const props = defineProps<{
    tenant: string;
    linked: boolean;
    types: LeaveType[];
    balances: Balance[];
    requests: LeaveRequest[];
    collective_days: MyCollectiveDay[];
    can: { manage: boolean };
}>();

const { form, ask, removal, cancelling, cancel } = useLeaveRequest(props.tenant);
const options = computed(() => props.types.map((kind) => ({ value: String(kind.id), label: kind.name })));
const chosen = computed(() => props.types.find((kind) => String(kind.id) === String(form.leave_type_id)));
// What was chosen for another type may not be allowed for this one.
watch(
    () => form.leave_type_id,
    () => (form.portion = ''),
);
const half = computed(() => form.portion !== '');
const refused = computed(() => (removal.errors as Record<string, string | undefined>).request);

function balanceHint(one: Balance): string {
    const parts = [
        one.pending ? `Saldo ${dayCount(one.balance)} hari, ${dayCount(one.pending)} hari menunggu keputusan` : null,
        one.expiring
            ? `${dayCount(one.expiring.days)} hari sisa tahun lalu hangus setelah ${formatDate(one.expiring.on)}`
            : null,
    ].filter((part) => part !== null);

    return parts.join('. ') || 'Bisa diajukan';
}

const about = computed(() => {
    const kind = chosen.value;
    if (!kind) return undefined;

    return [
        kind.paid ? 'Upah tetap dibayar' : 'Tanpa upah',
        kind.has_balance ? 'memotong saldo' : 'tidak memotong saldo',
        kind.half_day ? 'bisa setengah hari' : null,
        kind.max_days ? `paling banyak ${kind.max_days} hari kerja` : null,
        kind.needs_attachment ? 'wajib melampirkan surat' : null,
    ]
        .filter((part) => part !== null)
        .join(' · ');
});

const guide = computed(() => ({
    id: 'cuti-saya',
    tour: [
        {
            target: 'saldo',
            title: 'Saldo cuti',
            text: 'Sisa yang bisa diajukan sudah dikurangi pengajuan yang masih menunggu.',
        },
        {
            target: 'ajukan',
            title: 'Ajukan cuti',
            text: 'Pilih jenis dan tanggalnya. Hari libur dan hari di luar jadwal tidak dihitung.',
        },
        {
            target: 'riwayat',
            title: 'Pengajuan Anda',
            text: 'Lihat sedang menunggu siapa. Yang belum diputuskan masih bisa dibatalkan.',
        },
    ],
    steps: [
        'Pilih jenis cuti, tanggal mulai dan selesai, lalu tulis alasannya.',
        'Hanya hari kerja yang dihitung: roster Anda, atau Senin sampai Jumat/Sabtu, dikurangi hari libur.',
        'Bila jenisnya mengizinkan, pilih setengah hari di isian Lama. Paruh satunya tetap dihitung masuk kerja.',
        'Atasan Anda memutuskan. Selama menunggu, pengajuan bisa dibatalkan.',
        'Lihat siapa di tim yang cuti lewat tombol Kalender tim.',
        ...(props.can.manage ? ['Atur jenis cuti dan saldo karyawan lewat tombol Kelola cuti.'] : []),
    ],
}));
</script>

<template>
    <PageHeader :guide="guide" title="Cuti saya" description="Saldo cuti Anda dan pengajuan cuti atau izin.">
        <Button as-child variant="outline">
            <Link :href="leaveRoutes.calendar">
                <UsersRoundIcon aria-hidden="true" />
                Kalender tim
            </Link>
        </Button>
        <Button v-if="can.manage" as-child variant="outline">
            <Link :href="leaveRoutes.admin">
                <SettingsIcon aria-hidden="true" />
                Kelola cuti
            </Link>
        </Button>
    </PageHeader>

    <Notice v-if="!linked" tone="warning" class="mb-6">
        Akun Anda belum terhubung ke data karyawan yang aktif, jadi belum bisa mengajukan cuti. Hubungi HR.
    </Notice>
    <Notice v-if="refused" tone="danger" class="mb-6">{{ refused }}</Notice>

    <div data-tour="saldo" class="mb-6">
        <Stats v-if="balances.length">
            <Stat
                v-for="one in balances"
                :key="one.leave_type_id"
                :label="one.name"
                :value="`${dayCount(one.available)} hari`"
                :hint="balanceHint(one)"
                :icon="CalendarCheckIcon"
                :tone="one.available > 0 ? 'default' : 'warning'"
            />
        </Stats>
        <Notice v-else-if="linked" tone="info">
            Belum ada saldo cuti untuk Anda. Jenis yang tidak memakai saldo, seperti sakit, tetap bisa diajukan.
        </Notice>
    </div>

    <Notice v-if="collective_days.length" tone="info" class="mb-6">
        <p class="font-medium">Cuti bersama mendatang</p>
        <ul>
            <li v-for="one in collective_days" :key="one.day">
                {{ formatDate(one.day) }}: {{ one.name }}{{ one.working ? ' (Anda dijadwalkan tetap masuk)' : '' }}
            </li>
        </ul>
    </Notice>

    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
        <Card data-tour="ajukan">
            <CardHeader>
                <h2 class="text-base font-medium">Ajukan cuti</h2>
                <CardDescription v-if="!types.length">HR belum membuat jenis cuti.</CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="ask">
                    <FormField
                        id="leave-type"
                        v-slot="field"
                        label="Jenis cuti"
                        :hint="about"
                        :error="form.errors.leave_type_id"
                        required
                    >
                        <OptionSelect
                            id="leave-type"
                            v-model="form.leave_type_id"
                            class="w-full"
                            :options="options"
                            :disabled="!linked || !types.length"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        v-if="chosen?.half_day"
                        id="leave-length"
                        v-slot="field"
                        label="Lama"
                        :error="form.errors.portion"
                    >
                        <OptionSelect
                            id="leave-length"
                            v-model="form.portion"
                            class="w-full"
                            :options="lengthOptions"
                            :disabled="!linked"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="leave-from"
                            v-slot="field"
                            :label="half ? 'Tanggal' : 'Mulai'"
                            :error="form.errors.starts_on"
                            required
                        >
                            <DatePicker
                                id="leave-from"
                                v-model="form.starts_on"
                                :disabled="!linked"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            v-if="!half"
                            id="leave-to"
                            v-slot="field"
                            label="Selesai"
                            :error="form.errors.ends_on"
                            required
                        >
                            <DatePicker
                                id="leave-to"
                                v-model="form.ends_on"
                                :disabled="!linked"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <FormField id="leave-reason" v-slot="field" label="Alasan" :error="form.errors.reason" required>
                        <Textarea
                            id="leave-reason"
                            v-model="form.reason"
                            maxlength="500"
                            :disabled="!linked"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        v-if="chosen?.needs_attachment"
                        id="leave-attachment"
                        v-slot="field"
                        label="Lampiran"
                        hint="PDF, JPG, atau PNG, paling besar 5 MB. Hanya Anda, penyetuju, dan HR yang bisa membukanya."
                        :error="form.errors.attachment"
                        required
                    >
                        <FilePicker
                            id="leave-attachment"
                            v-model="form.attachment"
                            accept=".pdf,.jpg,.jpeg,.png"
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
                <h2 class="text-base font-medium">Pengajuan Anda</h2>
            </CardHeader>
            <CardContent>
                <Empty v-if="!requests.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><CalendarDaysIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada pengajuan</EmptyTitle>
                        <EmptyDescription>Cuti yang Anda ajukan tampil di sini beserta statusnya.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <ul v-else class="divide-y">
                    <li v-for="one in requests" :key="one.id" class="flex flex-col gap-1 py-3 first:pt-0">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <p class="font-medium break-words">{{ one.type_name }} · {{ dayCount(one.days) }} hari</p>
                            <Badge :variant="one.status === 'approved' ? 'default' : 'outline'">
                                {{ stateLabels[one.status] }}
                            </Badge>
                        </div>
                        <p class="text-sm text-muted-foreground">{{ spokenWhen(one) }}</p>
                        <p class="text-sm break-words">{{ one.reason }}</p>
                        <p
                            v-if="one.progress && (one.status === 'pending' || one.progress.note)"
                            class="text-sm break-words text-muted-foreground"
                        >
                            {{ describeProgress(one.progress) }}
                        </p>
                        <div class="flex flex-wrap gap-2">
                            <Button v-if="one.attachment" as-child variant="link" size="sm" class="px-0">
                                <a :href="leaveRoutes.attachment(one.id)">
                                    <PaperclipIcon aria-hidden="true" />
                                    {{ one.attachment }}
                                </a>
                            </Button>
                            <ConfirmDialog
                                v-if="one.status === 'pending'"
                                :open="cancelling === one.id"
                                title="Batalkan pengajuan ini?"
                                description="Penyetuju tidak perlu memutuskannya lagi. Anda bisa mengajukan ulang."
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
</template>
