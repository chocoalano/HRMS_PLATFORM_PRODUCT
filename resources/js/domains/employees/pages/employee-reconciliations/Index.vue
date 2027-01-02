<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { CircleCheckIcon, UploadIcon } from '@lucide/vue';
import { computed } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDate, formatDateTime, formatNumber } from '@/shared/lib/format';
import { employeeRoutes } from '../../api/routes';
import { useReconciliation } from '../../composables/useReconciliation';
import {
    documentKindLabels,
    duplicateLabels,
    reconciliationFieldLabels,
    reconciliationSourceLabels,
    signatureStateLabels,
    statusLabels,
} from '../../schemas/labels';
import type { EmployeeStatus, ReconciliationChecks, ReconciliationIssue } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { appName, nameApp } = useAppName();

const props = defineProps<{
    tenant: string;
    checks: ReconciliationChecks;
    issues: ReconciliationIssue[];
    owners: { sub: string; name: string }[];
    can: { update: boolean };
}>();

const { upload, compare, assign, settling, note, startSettling, settle } = useReconciliation(props.tenant);

const sources = Object.entries(reconciliationSourceLabels).map(([value, label]) => ({ value, label }));
const owners = computed(() => [
    { value: '', label: 'Belum ada penanggung jawab' },
    ...props.owners.map((owner) => ({ value: owner.sub, label: owner.name })),
]);

function read(field: string, value: string | null) {
    if (value === null) {
        return 'kosong';
    }

    return field === 'status' ? (statusLabels[value as EmployeeStatus] ?? value) : value;
}

const guide = computed(() => ({
    id: 'rekonsiliasi',
    tour: [
        {
            target: 'bandingkan',
            title: 'Bandingkan daftar',
            text: 'Unggah daftar karyawan dari Finance atau cabang untuk dicocokkan.',
        },
        {
            target: 'selisih',
            title: 'Selisih',
            text: 'Tiap perbedaan punya tenggat tujuh hari sampai ditandai selesai.',
        },
        {
            target: 'pemeriksaan',
            title: 'Pemeriksaan data',
            text: 'Data ganda, karyawan tanpa akun, serta dokumen kedaluwarsa atau belum ditandatangani.',
        },
    ],
    steps: [
        ...(props.can.update
            ? [
                  'Unggah daftar karyawan dari Finance atau cabang (CSV atau Excel), lalu tekan Bandingkan.',
                  'Tiap perbedaan menjadi satu selisih dengan tenggat tujuh hari. Pilih penanggung jawabnya.',
                  'Setelah dibereskan, tekan Tandai selesai dan tulis apa yang dilakukan.',
              ]
            : [
                  `Daftar selisih menunjukkan beda antara ${appName.value} dan data Finance atau cabang, beserta tenggatnya.`,
              ]),
        `Bagian Pemeriksaan data ${appName.value} menunjukkan data ganda, karyawan tanpa akun, dokumen kedaluwarsa, dan dokumen yang belum ditandatangani.`,
    ],
}));
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Rekonsiliasi"
        description="Cocokkan data karyawan dengan daftar Finance atau cabang, dan bereskan yang tidak cocok."
    />

    <Card data-tour="bandingkan" v-if="can.update" class="mb-6">
        <CardHeader>
            <h2 class="text-base font-medium">Bandingkan daftar</h2>
            <CardDescription>
                Baris pertama memuat nama kolom: <code class="font-mono text-xs">employee_number</code> wajib;
                <code class="font-mono text-xs">full_name, email, department, position, status</code> boleh ada. Sel
                kosong tidak dibandingkan.
            </CardDescription>
        </CardHeader>
        <CardContent>
            <form novalidate class="grid gap-4 md:grid-cols-[14rem_minmax(0,1fr)_auto]" @submit.prevent="compare">
                <FormField id="source" v-slot="field" label="Asal daftar" :error="upload.errors.source">
                    <OptionSelect
                        id="source"
                        v-model="upload.source"
                        class="w-full"
                        :options="sources"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="file" v-slot="field" label="File pembanding" :error="upload.errors.file">
                    <FilePicker
                        id="file"
                        :model-value="upload.file"
                        accept=".xlsx,.csv"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                        @update:model-value="upload.file = $event"
                    />
                </FormField>
                <Button type="submit" class="self-end" :disabled="upload.processing || !upload.file">
                    <UploadIcon aria-hidden="true" />
                    {{ upload.processing ? 'Membandingkan…' : 'Bandingkan' }}
                </Button>
            </form>
        </CardContent>
    </Card>

    <section data-tour="selisih" aria-labelledby="selisih" class="mb-8">
        <h2 id="selisih" class="mb-3 text-base font-medium">Selisih yang belum selesai ({{ issues.length }})</h2>

        <Empty v-if="!issues.length">
            <EmptyHeader>
                <EmptyMedia variant="icon"><CircleCheckIcon /></EmptyMedia>
                <EmptyTitle>Tidak ada selisih yang menunggu</EmptyTitle>
                <EmptyDescription>Selisih muncul di sini setelah sebuah daftar dibandingkan.</EmptyDescription>
            </EmptyHeader>
        </Empty>

        <ul v-else class="grid gap-4 lg:grid-cols-2">
            <li v-for="issue in issues" :key="issue.id">
                <Card class="h-full">
                    <CardHeader class="flex flex-wrap items-start justify-between gap-2">
                        <div class="min-w-0">
                            <h3 class="text-sm font-medium break-words">
                                {{ issue.employee_number }} ·
                                {{ nameApp(reconciliationFieldLabels[issue.field] ?? issue.field) }}
                            </h3>
                            <p class="text-sm text-muted-foreground">Tenggat {{ formatDate(issue.due_on) }}</p>
                        </div>
                        <div class="flex gap-1">
                            <Badge variant="secondary">{{ reconciliationSourceLabels[issue.source] }}</Badge>
                            <Badge v-if="issue.overdue" variant="destructive">Terlambat</Badge>
                        </div>
                    </CardHeader>
                    <CardContent class="flex flex-col gap-3">
                        <dl class="grid grid-cols-2 gap-3 text-sm">
                            <div>
                                <dt class="text-muted-foreground">Di {{ appName }}</dt>
                                <dd class="break-words">{{ read(issue.field, issue.hrms_value) }}</dd>
                            </div>
                            <div>
                                <dt class="text-muted-foreground">Di {{ reconciliationSourceLabels[issue.source] }}</dt>
                                <dd class="break-words">{{ read(issue.field, issue.source_value) }}</dd>
                            </div>
                        </dl>

                        <template v-if="can.update">
                            <OptionSelect
                                class="w-full"
                                :aria-label="`Penanggung jawab selisih ${issue.employee_number}`"
                                :options="owners"
                                :model-value="issue.owner_sub ?? ''"
                                @update:model-value="assign(issue.id, String($event))"
                            />
                            <form
                                v-if="settling === issue.id"
                                class="flex flex-col gap-2"
                                @submit.prevent="settle(issue.id)"
                            >
                                <Textarea
                                    v-model="note.resolution"
                                    aria-label="Apa yang dilakukan"
                                    placeholder="Misalnya: data di Finance sudah diperbaiki"
                                />
                                <p v-if="note.errors.resolution" class="text-sm text-destructive">
                                    {{ note.errors.resolution }}
                                </p>
                                <div class="flex flex-wrap gap-2">
                                    <Button
                                        type="submit"
                                        size="sm"
                                        :disabled="note.processing || !note.resolution.trim()"
                                    >
                                        Simpan
                                    </Button>
                                    <Button type="button" variant="outline" size="sm" @click="settling = null">
                                        Tidak jadi
                                    </Button>
                                </div>
                            </form>
                            <Button
                                v-else
                                variant="outline"
                                size="sm"
                                class="self-start"
                                @click="startSettling(issue.id)"
                            >
                                Tandai selesai
                            </Button>
                        </template>
                        <p v-else class="text-sm">Penanggung jawab: {{ issue.owner ?? 'belum ada' }}</p>
                    </CardContent>
                </Card>
            </li>
        </ul>
    </section>

    <section data-tour="pemeriksaan" aria-labelledby="pemeriksaan">
        <h2 id="pemeriksaan" class="mb-3 text-base font-medium">Pemeriksaan data {{ appName }}</h2>
        <div class="grid items-start gap-4 md:grid-cols-2 xl:grid-cols-4">
            <Card>
                <CardHeader>
                    <h3 class="text-sm font-medium">Data ganda ({{ formatNumber(checks.duplicates.length) }})</h3>
                    <CardDescription>Periksa apakah satu orang tercatat dua kali.</CardDescription>
                </CardHeader>
                <CardContent>
                    <p v-if="!checks.duplicates.length" class="text-sm text-muted-foreground">Tidak ditemukan.</p>
                    <ul v-else class="flex flex-col gap-3 text-sm">
                        <li v-for="(duplicate, index) in checks.duplicates" :key="index">
                            <p class="font-medium">{{ duplicateLabels[duplicate.field] }}</p>
                            <p v-for="record in duplicate.employees" :key="record.employee_id">
                                <Link :href="employeeRoutes.show(record.employee_id)" class="underline">
                                    {{ record.employee_number }} {{ record.full_name }}
                                </Link>
                            </p>
                        </li>
                    </ul>
                </CardContent>
            </Card>
            <Card>
                <CardHeader>
                    <h3 class="text-sm font-medium">Belum punya akun ({{ formatNumber(checks.unlinked.length) }})</h3>
                    <CardDescription>Karyawan aktif yang belum bisa masuk ke aplikasi.</CardDescription>
                </CardHeader>
                <CardContent>
                    <p v-if="!checks.unlinked.length" class="text-sm text-muted-foreground">Tidak ditemukan.</p>
                    <ul v-else class="flex max-h-64 flex-col gap-1 overflow-y-auto text-sm">
                        <li v-for="record in checks.unlinked" :key="record.employee_id">
                            <Link :href="employeeRoutes.show(record.employee_id)" class="underline">
                                {{ record.employee_number }} {{ record.full_name }}
                            </Link>
                        </li>
                    </ul>
                </CardContent>
            </Card>
            <Card>
                <CardHeader>
                    <h3 class="text-sm font-medium">
                        Dokumen kedaluwarsa ({{ formatNumber(checks.stale_documents.length) }})
                    </h3>
                    <CardDescription>Minta dokumen baru, lalu unggah di halaman karyawan.</CardDescription>
                </CardHeader>
                <CardContent>
                    <p v-if="!checks.stale_documents.length" class="text-sm text-muted-foreground">Tidak ditemukan.</p>
                    <ul v-else class="flex max-h-64 flex-col gap-2 overflow-y-auto text-sm">
                        <li v-for="(record, index) in checks.stale_documents" :key="index">
                            <Link :href="employeeRoutes.show(record.employee_id)" class="underline">
                                {{ record.employee_number }} {{ record.full_name }}
                            </Link>
                            <p class="text-muted-foreground">
                                {{ documentKindLabels[record.kind] }}
                                <template v-if="record.expired_on">
                                    habis {{ formatDate(record.expired_on) }}
                                </template>
                            </p>
                        </li>
                    </ul>
                </CardContent>
            </Card>
            <Card>
                <CardHeader>
                    <h3 class="text-sm font-medium">
                        Belum ditandatangani ({{ formatNumber(checks.unsigned.length) }})
                    </h3>
                    <CardDescription>Ditolak, atau menunggu lebih dari tujuh hari.</CardDescription>
                </CardHeader>
                <CardContent>
                    <p v-if="!checks.unsigned.length" class="text-sm text-muted-foreground">Tidak ditemukan.</p>
                    <ul v-else class="flex max-h-64 flex-col gap-2 overflow-y-auto text-sm">
                        <li v-for="(record, index) in checks.unsigned" :key="index">
                            <Link :href="employeeRoutes.show(record.employee.employee_id)" class="underline">
                                {{ record.employee.employee_number }} {{ record.employee.full_name }}
                            </Link>
                            <p class="text-muted-foreground">
                                {{ record.title }}: {{ signatureStateLabels[record.state] }}
                                <template v-if="record.sent_at"
                                    >, dikirim {{ formatDateTime(record.sent_at) }}</template
                                >
                            </p>
                            <p v-if="record.reason" class="break-words">Alasan: {{ record.reason }}</p>
                        </li>
                    </ul>
                </CardContent>
            </Card>
        </div>
    </section>
</template>
