<script setup lang="ts">
import { ArchiveIcon, CalendarDaysIcon, PencilIcon, PlusIcon, SparklesIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { useLeaveSetup } from '../composables/useLeaveSetup';
import { accrualOptions, employmentLabels, expiryOptions, monthNames } from '../schemas/labels';
import type { LeaveType } from '../types';

const props = defineProps<{ tenant: string; types: LeaveType[] }>();

const { editing, form, start, save, removal, archiving, archive, defaults, useDefaults } = useLeaveSetup(props.tenant);
const refused = computed(() => (removal.errors as Record<string, string | undefined>).request);

/** When the quota starts only matters while the way of giving it is being changed. */
const switching = computed(
    () => form.accrual !== 'manual' && form.accrual !== props.types.find((one) => one.id === editing.value)?.accrual,
);
const startOptions = computed(() => [
    { value: '', label: form.accrual === 'yearly' ? 'Tahun ini' : 'Bulan ini' },
    { value: 'next', label: form.accrual === 'yearly' ? 'Tahun depan' : 'Bulan depan' },
]);

const switches = [
    { key: 'paid', label: 'Upah tetap dibayar' },
    { key: 'has_balance', label: 'Memotong saldo cuti' },
    { key: 'half_day', label: 'Boleh diajukan setengah hari' },
    { key: 'needs_attachment', label: 'Wajib melampirkan surat' },
] as const;

function covers(kind: string, on: boolean | 'indeterminate') {
    form.employment_types =
        on === true ? [...form.employment_types, kind] : form.employment_types.filter((one) => one !== kind);
}

function summary(kind: LeaveType): string {
    return [
        kind.has_balance ? `jatah ${kind.default_days} hari` : 'tanpa saldo',
        kind.accrual === 'yearly' ? 'otomatis tiap tahun' : null,
        kind.accrual === 'monthly' ? 'otomatis tiap bulan' : null,
        kind.carry_max === null ? null : `dibawa ke tahun depan maks. ${kind.carry_max} hari`,
        kind.carry_expiry_month ? `sisa hangus setelah ${monthNames[kind.carry_expiry_month - 1]}` : null,
        kind.half_day ? 'bisa setengah hari' : null,
        kind.max_days ? `maks. ${kind.max_days} hari sekali ajukan` : null,
        kind.min_service_months ? `masa kerja ${kind.min_service_months} bulan` : null,
        kind.employment_types.length
            ? `hanya ${kind.employment_types.map((one) => employmentLabels[one] ?? one).join(', ')}`
            : null,
    ]
        .filter((part) => part !== null)
        .join(' · ');
}
</script>

<template>
    <Notice v-if="refused" tone="danger" class="mb-6">{{ refused }}</Notice>

    <Card class="max-w-3xl">
        <CardHeader class="flex flex-wrap items-center justify-between gap-2">
            <div>
                <h2 class="text-base font-medium">Jenis cuti</h2>
                <CardDescription>Apa yang bisa diajukan karyawan, dan syaratnya.</CardDescription>
            </div>
            <Button v-if="editing === null" size="sm" @click="start()">
                <PlusIcon aria-hidden="true" />
                Tambah jenis
            </Button>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <form
                v-if="editing !== null"
                novalidate
                class="flex flex-col gap-4 rounded-lg border p-4"
                @submit.prevent="save"
            >
                <FormField id="type-name" v-slot="field" label="Nama" :error="form.errors.name" required>
                    <Input
                        id="type-name"
                        v-model="form.name"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="flex flex-col gap-2">
                    <div v-for="one in switches" :key="one.key" class="flex items-center gap-2">
                        <Checkbox
                            :id="`type-${one.key}`"
                            :model-value="form[one.key]"
                            @update:model-value="form[one.key] = $event === true"
                        />
                        <Label :for="`type-${one.key}`" class="font-normal">{{ one.label }}</Label>
                    </div>
                </div>
                <div class="grid gap-4 sm:grid-cols-3">
                    <FormField
                        id="type-grant"
                        v-slot="field"
                        :label="form.accrual === 'manual' ? 'Jatah bawaan (hari)' : 'Jatah setahun (hari)'"
                        :error="form.errors.default_days"
                    >
                        <Input
                            id="type-grant"
                            v-model="form.default_days"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="type-max"
                        v-slot="field"
                        label="Maks. sekali ajukan"
                        hint="Kosongkan bila tidak dibatasi."
                        :error="form.errors.max_days"
                    >
                        <Input
                            id="type-max"
                            v-model="form.max_days"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="type-service"
                        v-slot="field"
                        label="Masa kerja (bulan)"
                        :error="form.errors.min_service_months"
                    >
                        <Input
                            id="type-service"
                            v-model="form.min_service_months"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <div
                    v-if="form.has_balance"
                    role="group"
                    aria-labelledby="type-yearly"
                    class="flex flex-col gap-3 rounded-lg border p-3"
                >
                    <p id="type-yearly" class="text-sm font-medium">Jatah dan sisa tahunan</p>
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="type-accrual"
                            v-slot="field"
                            label="Cara memberi jatah"
                            :error="form.errors.accrual"
                        >
                            <OptionSelect
                                id="type-accrual"
                                v-model="form.accrual"
                                class="w-full"
                                :options="accrualOptions"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            v-if="switching"
                            id="type-starts"
                            v-slot="field"
                            label="Mulai"
                            hint="Pilih yang berikutnya bila periode ini sudah Anda beri manual."
                        >
                            <OptionSelect
                                id="type-starts"
                                v-model="form.starts"
                                class="w-full"
                                :options="startOptions"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="type-carry"
                            v-slot="field"
                            label="Dibawa ke tahun berikutnya (hari)"
                            hint="Kosongkan untuk membawa semua."
                            :error="form.errors.carry_max"
                        >
                            <Input
                                id="type-carry"
                                v-model="form.carry_max"
                                inputmode="numeric"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="type-expiry"
                            v-slot="field"
                            label="Sisa bawaan hangus"
                            hint="Sisa tahun lalu dipakai lebih dulu."
                            :error="form.errors.carry_expiry_month"
                        >
                            <OptionSelect
                                id="type-expiry"
                                v-model="form.carry_expiry_month"
                                class="w-full"
                                :options="expiryOptions"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <p class="text-sm text-muted-foreground">
                        Batas sisa dan hangus berlaku mulai pergantian tahun berikutnya. Tahun berjalan tidak diubah.
                    </p>
                </div>
                <div role="group" aria-labelledby="type-for" class="flex flex-col gap-2">
                    <p id="type-for" class="text-sm font-medium">Berlaku untuk status kerja</p>
                    <p class="text-sm text-muted-foreground">Tanpa centang berarti berlaku untuk semua.</p>
                    <div class="flex flex-wrap gap-x-4 gap-y-2">
                        <div v-for="(label, kind) in employmentLabels" :key="kind" class="flex items-center gap-2">
                            <Checkbox
                                :id="`type-for-${kind}`"
                                :model-value="form.employment_types.includes(String(kind))"
                                @update:model-value="covers(String(kind), $event)"
                            />
                            <Label :for="`type-for-${kind}`" class="font-normal">{{ label }}</Label>
                        </div>
                    </div>
                </div>
                <div class="flex flex-wrap gap-2">
                    <Button type="submit" :disabled="form.processing">
                        {{ form.processing ? 'Menyimpan…' : 'Simpan jenis' }}
                    </Button>
                    <Button type="button" variant="outline" :disabled="form.processing" @click="editing = null">
                        Tidak jadi
                    </Button>
                </div>
            </form>

            <Empty v-if="!types.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><CalendarDaysIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada jenis cuti</EmptyTitle>
                    <EmptyDescription>
                        Mulai dari aturan dasar menurut UU 13/2003 lalu sesuaikan dengan peraturan perusahaan Anda.
                    </EmptyDescription>
                </EmptyHeader>
                <Button :disabled="defaults.processing" @click="useDefaults">
                    <SparklesIcon aria-hidden="true" />
                    Pakai aturan dasar
                </Button>
            </Empty>
            <ul v-else class="divide-y">
                <li v-for="one in types" :key="one.id" class="flex flex-wrap items-center justify-between gap-2 py-2">
                    <div class="min-w-0">
                        <p class="flex flex-wrap items-center gap-2 font-medium break-words">
                            {{ one.name }}
                            <Badge v-if="!one.paid" variant="outline">Tanpa upah</Badge>
                            <Badge v-if="one.needs_attachment" variant="secondary">Wajib surat</Badge>
                        </p>
                        <p class="text-sm text-muted-foreground">{{ summary(one) }}</p>
                    </div>
                    <div class="flex gap-1">
                        <Button size="icon-sm" variant="ghost" :aria-label="`Ubah ${one.name}`" @click="start(one)">
                            <PencilIcon aria-hidden="true" />
                        </Button>
                        <ConfirmDialog
                            :open="archiving === one.id"
                            title="Arsipkan jenis cuti ini?"
                            description="Tidak bisa diajukan lagi. Pengajuan dan saldo yang sudah ada tetap tersimpan."
                            confirm-label="Arsipkan"
                            :processing="removal.processing"
                            destructive
                            @update:open="archiving = $event ? one.id : null"
                            @confirm="archive(one.id)"
                        >
                            <template #trigger>
                                <Button size="icon-sm" variant="ghost" :aria-label="`Arsipkan ${one.name}`">
                                    <ArchiveIcon aria-hidden="true" />
                                </Button>
                            </template>
                        </ConfirmDialog>
                    </div>
                </li>
            </ul>
        </CardContent>
    </Card>
</template>
