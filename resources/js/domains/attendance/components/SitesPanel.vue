<script setup lang="ts">
import { ArchiveIcon, LocateFixedIcon, MapPinIcon, PencilIcon, PlusIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PeoplePicker from '@/shared/components/layout/PeoplePicker.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDate } from '@/shared/lib/format';
import { attendanceRoutes } from '../api/routes';
import { useSites } from '../composables/useSites';
import { zoneLabels } from '../schemas/labels';
import NetworkFields from './NetworkFields.vue';
import type { Assignment, BranchChoice, PersonChoice, Site } from '../types';

const props = defineProps<{
    tenant: string;
    sites: Site[];
    people: PersonChoice[];
    assignments: Assignment[];
    branches: BranchChoice[];
    yourIp: string;
}>();

const {
    site,
    siteForm,
    startSite,
    saveSite,
    located,
    locating,
    useMyPosition,
    assignmentForm,
    assign,
    removal,
    removing,
    remove,
} = useSites(props.tenant);

const zones = Object.entries(zoneLabels).map(([value, label]) => ({ value, label }));
const branchOptions = computed(() => [
    { value: '', label: 'Tidak ditautkan' },
    ...props.branches.map((branch) => ({ value: branch.id.toString(), label: branch.label })),
]);
const siteOptions = computed(() => [
    { value: '', label: 'Pilih lokasi' },
    ...props.sites.map((one) => ({ value: one.id.toString(), label: one.name })),
]);
const assignedTo = (id: number) => props.assignments.filter((one) => one.site_id === id);
const refused = computed(() => (removal.errors as Record<string, string | undefined>).site);
</script>

<template>
    <Notice v-if="refused" tone="danger" class="mb-6">{{ refused }}</Notice>

    <div class="grid items-start gap-6 xl:grid-cols-2">
        <Card data-tour="lokasi">
            <CardHeader class="flex flex-wrap items-center justify-between gap-2">
                <h2 class="text-base font-medium">Lokasi absensi</h2>
                <Button v-if="site === null" size="sm" @click="startSite()">
                    <PlusIcon aria-hidden="true" />
                    Tambah lokasi
                </Button>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <form
                    v-if="site !== null"
                    novalidate
                    class="flex flex-col gap-4 rounded-lg border p-4"
                    @submit.prevent="saveSite"
                >
                    <FormField id="site-name" v-slot="field" label="Nama lokasi" :error="siteForm.errors.name" required>
                        <Input
                            id="site-name"
                            v-model="siteForm.name"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="site-branch" v-slot="field" label="Cabang" :error="siteForm.errors.branch_id">
                        <OptionSelect
                            id="site-branch"
                            v-model="siteForm.branch_id"
                            class="w-full"
                            :options="branchOptions"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="site-latitude"
                            v-slot="field"
                            label="Garis lintang"
                            hint="Contoh: -6.175392"
                            :error="siteForm.errors.latitude"
                            required
                        >
                            <Input
                                id="site-latitude"
                                v-model="siteForm.latitude"
                                inputmode="decimal"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="site-longitude"
                            v-slot="field"
                            label="Garis bujur"
                            hint="Contoh: 106.827153"
                            :error="siteForm.errors.longitude"
                            required
                        >
                            <Input
                                id="site-longitude"
                                v-model="siteForm.longitude"
                                inputmode="decimal"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <div class="flex flex-col items-start gap-1">
                        <Button type="button" variant="outline" size="sm" :disabled="locating" @click="useMyPosition">
                            <Spinner v-if="locating" />
                            <LocateFixedIcon v-else aria-hidden="true" />
                            Pakai posisi saya sekarang
                        </Button>
                        <p v-if="located" role="status" class="text-sm text-muted-foreground">{{ located }}</p>
                    </div>
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="site-radius"
                            v-slot="field"
                            label="Radius (meter)"
                            hint="10 sampai 5000 meter."
                            :error="siteForm.errors.radius_m"
                            required
                        >
                            <Input
                                id="site-radius"
                                v-model="siteForm.radius_m"
                                inputmode="numeric"
                                autocomplete="off"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="site-zone"
                            v-slot="field"
                            label="Zona waktu"
                            :error="siteForm.errors.zone"
                            required
                        >
                            <OptionSelect
                                id="site-zone"
                                v-model="siteForm.zone"
                                class="w-full"
                                :options="zones"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <NetworkFields
                        id="site"
                        v-model:addresses="siteForm.allowed_networks"
                        v-model:wifi="siteForm.wifi"
                        v-model:rule="siteForm.network_rule"
                        :errors="siteForm.errors"
                        :your-ip="yourIp"
                    />
                    <div class="flex flex-wrap gap-2">
                        <Button type="submit" :disabled="siteForm.processing">
                            {{ siteForm.processing ? 'Menyimpan…' : 'Simpan lokasi' }}
                        </Button>
                        <Button type="button" variant="outline" :disabled="siteForm.processing" @click="site = null">
                            Tidak jadi
                        </Button>
                    </div>
                </form>

                <Empty v-if="!sites.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><MapPinIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada lokasi absensi</EmptyTitle>
                        <EmptyDescription>
                            Tambahkan kantor atau tempat kerja lebih dulu, lalu tugaskan karyawan ke sana.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <ul v-else class="divide-y">
                    <li
                        v-for="one in sites"
                        :key="one.id"
                        class="flex flex-wrap items-center justify-between gap-2 py-2"
                    >
                        <div class="min-w-0">
                            <p class="font-medium break-words">{{ one.name }}</p>
                            <p class="text-sm text-muted-foreground">
                                Radius {{ one.radius_m }} m · {{ zoneLabels[one.zone] }} ·
                                {{ assignedTo(one.id).length }} orang
                            </p>
                            <p v-if="one.allowed_networks || one.wifi.length" class="text-sm text-muted-foreground">
                                Jaringan dibatasi ·
                                {{
                                    one.network_rule === 'block'
                                        ? 'di luar jaringan ditolak'
                                        : 'di luar jaringan ditinjau'
                                }}
                            </p>
                        </div>
                        <div class="flex gap-1">
                            <Button
                                size="icon-sm"
                                variant="ghost"
                                :aria-label="`Ubah ${one.name}`"
                                @click="startSite(one)"
                            >
                                <PencilIcon aria-hidden="true" />
                            </Button>
                            <ConfirmDialog
                                :open="removing === `site-${one.id}`"
                                title="Arsipkan lokasi ini?"
                                description="Lokasi tidak bisa dipakai lagi. Riwayat absensi di sana tetap tersimpan."
                                confirm-label="Arsipkan"
                                :processing="removal.processing"
                                destructive
                                @update:open="removing = $event ? `site-${one.id}` : null"
                                @confirm="remove(attendanceRoutes.site(one.id))"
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

        <Card data-tour="penugasan">
            <CardHeader>
                <h2 class="text-base font-medium">Penugasan lokasi</h2>
                <p class="text-sm text-muted-foreground">
                    Seseorang hanya bisa absen bila ditugaskan ke sedikitnya satu lokasi.
                </p>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <form v-if="sites.length" novalidate class="flex flex-col gap-4" @submit.prevent="assign">
                    <FormField id="assign-people" label="Karyawan" :error="assignmentForm.errors.employee_ids" required>
                        <PeoplePicker id="assign-people" v-model="assignmentForm.employee_ids" :people="people" />
                    </FormField>
                    <div class="grid gap-4 sm:grid-cols-2">
                        <FormField
                            id="assign-site"
                            v-slot="field"
                            label="Lokasi"
                            :error="assignmentForm.errors.site_id"
                            required
                        >
                            <OptionSelect
                                id="assign-site"
                                v-model="assignmentForm.site_id"
                                class="w-full"
                                :options="siteOptions"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                        <FormField
                            id="assign-starts"
                            v-slot="field"
                            label="Mulai tanggal"
                            :error="assignmentForm.errors.starts_on"
                            required
                        >
                            <DatePicker
                                id="assign-starts"
                                v-model="assignmentForm.starts_on"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <div class="flex items-start gap-3">
                        <Checkbox
                            id="assign-flexible"
                            :model-value="assignmentForm.flexible"
                            @update:model-value="assignmentForm.flexible = $event === true"
                        />
                        <Label for="assign-flexible" class="flex flex-col items-start gap-1 font-normal">
                            Mode fleksibel
                            <span class="text-muted-foreground">
                                Untuk pekerja lapangan: posisi dicatat, tanpa batas radius.
                            </span>
                        </Label>
                    </div>
                    <Button type="submit" class="self-start" :disabled="assignmentForm.processing">
                        {{ assignmentForm.processing ? 'Menugaskan…' : 'Tugaskan' }}
                    </Button>
                </form>

                <p v-if="!assignments.length" class="text-sm text-muted-foreground">
                    Belum ada karyawan yang ditugaskan.
                </p>
                <ul v-else class="max-h-96 divide-y overflow-y-auto">
                    <li
                        v-for="one in assignments"
                        :key="one.id"
                        class="flex flex-wrap items-center justify-between gap-2 py-2"
                    >
                        <div class="min-w-0">
                            <p class="font-medium break-words">{{ one.employee }}</p>
                            <p class="text-sm text-muted-foreground">
                                {{ sites.find((each) => each.id === one.site_id)?.name }} · sejak
                                {{ formatDate(one.starts_on) }}
                            </p>
                        </div>
                        <div class="flex items-center gap-2">
                            <Badge v-if="one.flexible" variant="outline">Fleksibel</Badge>
                            <ConfirmDialog
                                :open="removing === `assignment-${one.id}`"
                                title="Hentikan penugasan ini?"
                                :description="`${one.employee} tidak bisa lagi absen masuk di lokasi ini. Yang sedang bekerja masih bisa absen pulang hari ini.`"
                                confirm-label="Hentikan"
                                :processing="removal.processing"
                                destructive
                                @update:open="removing = $event ? `assignment-${one.id}` : null"
                                @confirm="remove(attendanceRoutes.siteAssignment(one.id))"
                            >
                                <template #trigger>
                                    <Button size="sm" variant="outline">Hentikan</Button>
                                </template>
                            </ConfirmDialog>
                        </div>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
