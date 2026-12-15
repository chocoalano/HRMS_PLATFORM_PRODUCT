<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { CpuIcon, PlusIcon, Trash2Icon, UploadIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { attendanceRoutes } from '../api/routes';
import { useMachines } from '../composables/useMachines';
import type { Machine, MachinePin, PersonChoice, Site } from '../types';

const props = defineProps<{
    tenant: string;
    sites: Site[];
    people: PersonChoice[];
    machines: Machine[];
    pins: MachinePin[];
}>();

const { machine, add, removal, removing, remove, pin, savePin, clearPin, log, upload } = useMachines(props.tenant);

const page = usePage();
const secret = computed(() => page.flash.machine_secret);
const imported = computed(() => page.flash.machine_import);

const siteOptions = computed(() => [
    { value: '', label: 'Pilih lokasi' },
    ...props.sites.map((one) => ({ value: String(one.id), label: one.name })),
]);
const personOptions = computed(() => [
    { value: '', label: 'Pilih karyawan' },
    ...props.people.map((one) => ({ value: String(one.id), label: `${one.number} · ${one.name}` })),
]);
const siteName = (id: number) => props.sites.find((one) => one.id === id)?.name ?? 'Lokasi diarsipkan';
</script>

<template>
    <div class="flex max-w-3xl flex-col gap-6">
        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">PIN karyawan di mesin</h2>
                <CardDescription>
                    Nomor yang dipakai mesin untuk mengenali karyawan. Tanpa PIN, catatan mesin tidak bisa dicocokkan.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <form novalidate class="grid items-start gap-4 sm:grid-cols-[2fr_1fr_auto]" @submit.prevent="savePin">
                    <FormField
                        id="pin-employee"
                        v-slot="field"
                        label="Karyawan"
                        :error="pin.errors.employee_id"
                        required
                    >
                        <OptionSelect
                            id="pin-employee"
                            v-model="pin.employee_id"
                            class="w-full"
                            :options="personOptions"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="pin-number" v-slot="field" label="PIN" :error="pin.errors.pin" required>
                        <Input
                            id="pin-number"
                            v-model="pin.pin"
                            autocomplete="off"
                            inputmode="numeric"
                            maxlength="20"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="sm:mt-6" :disabled="pin.processing">Simpan PIN</Button>
                </form>
                <p v-if="!pins.length" class="text-sm text-muted-foreground">Belum ada PIN yang diisi.</p>
                <ul v-else class="divide-y">
                    <li v-for="one in pins" :key="one.employee_id" class="flex items-center justify-between gap-2 py-2">
                        <p class="min-w-0 break-words">
                            <span class="font-medium">{{ one.employee }}</span>
                            <span class="text-muted-foreground"> PIN {{ one.pin }}</span>
                        </p>
                        <Button
                            size="icon-sm"
                            variant="ghost"
                            :aria-label="`Hapus PIN ${one.employee}`"
                            :disabled="pin.processing"
                            @click="clearPin(one.employee_id)"
                        >
                            <Trash2Icon aria-hidden="true" />
                        </Button>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Unggah log mesin</h2>
                <CardDescription>
                    Berkas CSV atau teks berisi baris <code>PIN;waktu;masuk/pulang</code>, misalnya
                    <code>12;2026-12-14 07:55;masuk</code>. Waktu menurut jam di lokasi. Baris yang sudah pernah masuk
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
                            accept=".csv,.txt,text/csv,text/plain"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="self-start" :disabled="log.processing || !log.file">
                        <UploadIcon aria-hidden="true" />
                        Unggah
                    </Button>
                </form>
                <Notice v-if="imported" :tone="imported.rejected.length ? 'warning' : 'success'">
                    {{ imported.accepted }} absen masuk, {{ imported.duplicate }} sudah pernah masuk,
                    {{ imported.rejected.length }} baris ditolak.
                    <ul v-if="imported.rejected.length" class="mt-1 list-disc pl-4">
                        <li v-for="one in imported.rejected.slice(0, 20)" :key="one.line">
                            Baris {{ one.line }}: {{ one.reason }}
                        </li>
                    </ul>
                </Notice>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Adapter mesin (kirim otomatis)</h2>
                <CardDescription>
                    Untuk program perantara yang membaca mesin lalu mengirim ke sini. Tiap mesin punya kunci sendiri
                    untuk menandatangani kirimannya.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <Notice v-if="secret" tone="warning" title="Salin kunci ini sekarang">
                    Kunci tidak ditampilkan lagi. Alamat kirim:
                    <code class="break-all">{{ attendanceRoutes.machinePunches(secret.id) }}</code><br />
                    Kunci: <code class="break-all">{{ secret.secret }}</code>
                </Notice>
                <form novalidate class="grid items-start gap-4 sm:grid-cols-[2fr_2fr_auto]" @submit.prevent="add">
                    <FormField
                        id="machine-name"
                        v-slot="field"
                        label="Nama mesin"
                        :error="machine.errors.name"
                        required
                    >
                        <Input
                            id="machine-name"
                            v-model="machine.name"
                            autocomplete="off"
                            placeholder="Misalnya Pintu depan"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="machine-site" v-slot="field" label="Lokasi" :error="machine.errors.site_id" required>
                        <OptionSelect
                            id="machine-site"
                            v-model="machine.site_id"
                            class="w-full"
                            :options="siteOptions"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="sm:mt-6" :disabled="machine.processing">
                        <PlusIcon aria-hidden="true" />
                        Tambah
                    </Button>
                </form>
                <Empty v-if="!machines.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><CpuIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada mesin</EmptyTitle>
                        <EmptyDescription>Tanpa adapter pun, log mesin tetap bisa diunggah di atas.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <ul v-else class="divide-y">
                    <li v-for="one in machines" :key="one.id" class="flex items-center justify-between gap-2 py-2">
                        <div class="min-w-0">
                            <p class="font-medium break-words">{{ one.name }}</p>
                            <p class="text-sm text-muted-foreground">
                                {{ siteName(one.site_id) }} ·
                                {{ one.last_seen ? `terakhir mengirim ${one.last_seen}` : 'belum pernah mengirim' }}
                            </p>
                        </div>
                        <ConfirmDialog
                            :open="removing === one.id"
                            title="Cabut mesin ini?"
                            description="Kuncinya tidak berlaku lagi. Absen yang sudah masuk tetap ada."
                            confirm-label="Cabut"
                            :processing="removal.processing"
                            destructive
                            @update:open="removing = $event ? one.id : null"
                            @confirm="remove(one.id)"
                        >
                            <template #trigger>
                                <Button size="icon-sm" variant="ghost" :aria-label="`Cabut ${one.name}`">
                                    <Trash2Icon aria-hidden="true" />
                                </Button>
                            </template>
                        </ConfirmDialog>
                    </li>
                </ul>
            </CardContent>
        </Card>
    </div>
</template>
