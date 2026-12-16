<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { Columns3Icon, Trash2Icon, UploadIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Table, TableBody, TableCell, TableRow } from '@/shared/components/ui/table';
import { CUSTOM, PLAIN, useMachineLog } from '../composables/useMachineLog';
import { dateOrderLabels } from '../schemas/logMapping';
import type { LogProfile, Site } from '../types';

const props = defineProps<{ tenant: string; sites: Site[]; profiles: LogProfile[] }>();

const { log, choices, rows, columns, ready, reader, preview, upload, removal, removing, removeProfile } = useMachineLog(
    props.tenant,
);

const page = usePage();
const imported = computed(() => page.flash.machine_import);
const errors = computed(() => log.errors as Record<string, string | undefined>);

const siteOptions = computed(() => [
    { value: '', label: 'Pilih lokasi' },
    ...props.sites.map((one) => ({ value: String(one.id), label: one.name })),
]);
const layoutOptions = computed(() => [
    { value: PLAIN, label: 'Standar: PIN, waktu, masuk/pulang' },
    ...props.profiles.map((one) => ({ value: String(one.id), label: `Profil: ${one.name}` })),
    { value: CUSTOM, label: 'Petakan kolom sendiri' },
]);
const saved = computed(() => props.profiles.find((one) => String(one.id) === log.layout));
const chosen = computed(() => [{ value: '', label: 'Pilih kolom' }, ...columns.value]);
const orderOptions = Object.entries(dateOrderLabels).map(([value, label]) => ({ value, label }));
const zoneOptions = [
    { value: '', label: 'Ikut zona lokasi' },
    { value: 'wib', label: 'WIB' },
    { value: 'wita', label: 'WITA' },
    { value: 'wit', label: 'WIT' },
];
</script>

<template>
    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">Unggah log mesin</h2>
            <CardDescription>
                Berkas Excel (.xlsx, .xls), CSV, atau teks, paling besar 5 MB dan 62 hari ke belakang. Bila berkas tidak
                menyebut siapa pulang, ketukan pertama dibaca masuk dan terakhir pulang. Baris yang sudah pernah masuk
                dilewati.
            </CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <form novalidate class="flex flex-col gap-4" @submit.prevent="upload">
                <FormField id="log-site" v-slot="field" label="Lokasi mesin" :error="log.errors.site_id" required>
                    <OptionSelect
                        id="log-site"
                        v-model="log.site_id"
                        class="w-full sm:w-72"
                        :options="siteOptions"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="log-file" v-slot="field" label="Berkas log" :error="log.errors.file" required>
                    <FilePicker
                        id="log-file"
                        v-model="log.file"
                        accept=".csv,.txt,.xlsx,.xls"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="log-layout" v-slot="field" label="Susunan kolom" :error="errors.profile_id">
                    <div class="flex items-center gap-2">
                        <OptionSelect
                            id="log-layout"
                            v-model="log.layout"
                            class="w-full sm:w-72"
                            :options="layoutOptions"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                        <ConfirmDialog
                            v-if="saved"
                            v-model:open="removing"
                            title="Hapus profil pemetaan ini?"
                            :description="`Profil ${saved.name} dihapus. Absen yang sudah masuk tetap ada.`"
                            confirm-label="Hapus profil"
                            :processing="removal.processing"
                            destructive
                            @confirm="removeProfile"
                        >
                            <template #trigger>
                                <Button
                                    type="button"
                                    size="icon-sm"
                                    variant="ghost"
                                    :aria-label="`Hapus profil ${saved.name}`"
                                >
                                    <Trash2Icon aria-hidden="true" />
                                </Button>
                            </template>
                        </ConfirmDialog>
                    </div>
                </FormField>

                <div v-if="log.layout === CUSTOM" class="flex flex-col gap-4 rounded-lg border p-4">
                    <p class="text-sm text-muted-foreground">
                        Pilih berkas, tekan Baca kolom, lalu tunjukkan isi tiap kolom.
                    </p>
                    <Button
                        type="button"
                        variant="outline"
                        class="self-start"
                        :disabled="!log.file || reader.processing"
                        @click="preview"
                    >
                        <Columns3Icon aria-hidden="true" />
                        Baca kolom
                    </Button>
                    <p v-if="reader.errors.file" class="text-sm text-destructive">{{ reader.errors.file }}</p>
                    <p v-if="errors.mapping" class="text-sm text-destructive">{{ errors.mapping }}</p>

                    <template v-if="rows.length">
                        <div class="max-h-60 overflow-auto rounded-md border">
                            <Table>
                                <TableBody>
                                    <TableRow v-for="(row, at) in rows" :key="at">
                                        <TableCell
                                            v-for="(cell, column) in row"
                                            :key="column"
                                            class="whitespace-nowrap"
                                            :class="{ 'font-medium': at === 0 && choices.header_row }"
                                        >
                                            {{ cell }}
                                        </TableCell>
                                    </TableRow>
                                </TableBody>
                            </Table>
                        </div>
                        <div class="flex items-center gap-2">
                            <Checkbox
                                id="log-header"
                                :model-value="choices.header_row"
                                @update:model-value="choices.header_row = $event === true"
                            />
                            <Label for="log-header">Baris pertama adalah judul kolom</Label>
                        </div>
                        <div class="grid gap-4 sm:grid-cols-2">
                            <FormField id="map-pin" label="Kolom PIN" required>
                                <OptionSelect id="map-pin" v-model="choices.pin" class="w-full" :options="chosen" />
                            </FormField>
                            <FormField id="map-date" label="Kolom tanggal (atau waktu)" required>
                                <OptionSelect id="map-date" v-model="choices.date" class="w-full" :options="chosen" />
                            </FormField>
                            <FormField id="map-clock" label="Kolom jam">
                                <OptionSelect
                                    id="map-clock"
                                    v-model="choices.clock"
                                    class="w-full"
                                    :options="[{ value: '', label: 'Jam ada di kolom tanggal' }, ...columns]"
                                />
                            </FormField>
                            <FormField id="map-order" label="Urutan tanggal">
                                <OptionSelect
                                    id="map-order"
                                    :model-value="choices.order"
                                    class="w-full"
                                    :options="orderOptions"
                                    @update:model-value="choices.order = $event as typeof choices.order"
                                />
                            </FormField>
                            <FormField id="map-zone" label="Zona waktu jam mesin">
                                <OptionSelect
                                    id="map-zone"
                                    v-model="choices.zone"
                                    class="w-full"
                                    :options="zoneOptions"
                                />
                            </FormField>
                            <FormField id="map-status" label="Kolom masuk/pulang">
                                <OptionSelect
                                    id="map-status"
                                    v-model="choices.status"
                                    class="w-full"
                                    :options="[{ value: '', label: 'Tidak ada' }, ...columns]"
                                />
                            </FormField>
                            <template v-if="choices.status !== '' && !choices.auto">
                                <FormField id="map-in" label="Tulisan untuk masuk" hint="Pisahkan dengan koma.">
                                    <Input id="map-in" v-model="choices.arriving" autocomplete="off" />
                                </FormField>
                                <FormField id="map-out" label="Tulisan untuk pulang" hint="Pisahkan dengan koma.">
                                    <Input id="map-out" v-model="choices.leaving" autocomplete="off" />
                                </FormField>
                            </template>
                        </div>
                        <div class="flex items-center gap-2">
                            <Checkbox
                                id="map-auto"
                                :model-value="choices.auto"
                                @update:model-value="choices.auto = $event === true"
                            />
                            <Label for="map-auto">Abaikan status, tentukan masuk/pulang dari jam</Label>
                        </div>
                        <FormField
                            id="map-save"
                            v-slot="field"
                            label="Simpan sebagai profil"
                            hint="Kosongkan bila tidak perlu disimpan. Nama yang sama menimpa profil lama."
                            :error="errors.save_as"
                        >
                            <Input
                                id="map-save"
                                v-model="log.save_as"
                                autocomplete="off"
                                maxlength="100"
                                placeholder="Misalnya Mesin lobi"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </template>
                </div>

                <Button type="submit" class="self-start" :disabled="log.processing || !ready">
                    <UploadIcon aria-hidden="true" />
                    Unggah
                </Button>
            </form>
            <Notice v-if="imported" :tone="imported.rejected.length ? 'warning' : 'success'">
                {{ imported.accepted }} ketukan dicatat, {{ imported.duplicate }} sudah pernah masuk,
                {{ imported.ignored }} ketukan ganda diabaikan, {{ imported.rejected.length }} baris ditolak.
                <ul v-if="imported.rejected.length" class="mt-1 list-disc pl-4">
                    <li v-for="one in imported.rejected.slice(0, 20)" :key="one.line">
                        Baris {{ one.line }}: {{ one.reason }}
                    </li>
                </ul>
            </Notice>
        </CardContent>
    </Card>
</template>
