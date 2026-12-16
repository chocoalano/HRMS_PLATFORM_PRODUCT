<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { CpuIcon, PlusIcon, RefreshCwIcon, Settings2Icon, Trash2Icon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { attendanceRoutes } from '../api/routes';
import { useMachines } from '../composables/useMachines';
import type { LogProfile, Machine, MachinePin, PersonChoice, Site } from '../types';
import MachineLogCard from './MachineLogCard.vue';
import MachinePushFields from './MachinePushFields.vue';
import MachineSettingsDialog from './MachineSettingsDialog.vue';

const props = defineProps<{
    tenant: string;
    sites: Site[];
    people: PersonChoice[];
    machines: Machine[];
    pins: MachinePin[];
    profiles: LogProfile[];
}>();

const {
    machine,
    add,
    settings,
    editing,
    edit,
    saveSettings,
    resending,
    resend,
    removal,
    removing,
    remove,
    pin,
    savePin,
    clearPin,
} = useMachines(props.tenant);

const page = usePage();
const secret = computed(() => page.flash.machine_secret);

const siteOptions = computed(() => [
    { value: '', label: 'Pilih lokasi' },
    ...props.sites.map((one) => ({ value: String(one.id), label: one.name })),
]);
const personOptions = computed(() => [
    { value: '', label: 'Pilih karyawan' },
    ...props.people.map((one) => ({ value: String(one.id), label: `${one.number} · ${one.name}` })),
]);
const siteName = (id: number) => props.sites.find((one) => one.id === id)?.name ?? 'Lokasi diarsipkan';
const editedName = computed(() => props.machines.find((one) => one.id === editing.value)?.name ?? 'mesin');
// What is typed into the machine's own network menu.
const server = window.location.hostname;
const port = window.location.port || (window.location.protocol === 'https:' ? '443' : '80');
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

        <MachineLogCard :tenant="tenant" :sites="sites" :profiles="profiles" />

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Mesin yang mengirim otomatis</h2>
                <CardDescription>
                    Mesin ber-ADMS mengirim sendiri: isi nomor serinya, lalu di menu jaringan mesin isi alamat server
                    <code class="break-all">{{ server }}</code> dan port <code>{{ port }}</code>. Mesin lain memakai
                    program penghubung dengan kunci per mesin.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <Notice v-if="secret" tone="warning" title="Salin kunci ini sekarang">
                    Kunci tidak ditampilkan lagi. Untuk program penghubung:<br />
                    Alamat kirim: <code class="break-all">{{ attendanceRoutes.machinePunches(secret.id) }}</code><br />
                    Nomor mesin: <code>{{ secret.id }}</code><br />
                    ID perusahaan: <code class="break-all">{{ tenant }}</code><br />
                    Kunci: <code class="break-all">{{ secret.secret }}</code>
                </Notice>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="add">
                    <div class="grid items-start gap-4 sm:grid-cols-2">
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
                        <FormField
                            id="machine-site"
                            v-slot="field"
                            label="Lokasi"
                            :error="machine.errors.site_id"
                            required
                        >
                            <OptionSelect
                                id="machine-site"
                                v-model="machine.site_id"
                                class="w-full"
                                :options="siteOptions"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>
                    </div>
                    <MachinePushFields
                        id="machine-new"
                        v-model:serial="machine.serial_number"
                        v-model:networks="machine.allowed_networks"
                        v-model:reads-status="machine.reads_status"
                        :errors="machine.errors"
                    />
                    <Button type="submit" class="self-start" :disabled="machine.processing">
                        <PlusIcon aria-hidden="true" />
                        Tambah
                    </Button>
                </form>
                <Empty v-if="!machines.length">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><CpuIcon /></EmptyMedia>
                        <EmptyTitle>Belum ada mesin</EmptyTitle>
                        <EmptyDescription>Tanpa ini pun, log mesin tetap bisa diunggah di atas.</EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <ul v-else class="divide-y">
                    <li v-for="one in machines" :key="one.id" class="flex items-start justify-between gap-2 py-3">
                        <div class="min-w-0">
                            <p class="font-medium break-words">{{ one.name }}</p>
                            <p class="text-sm text-muted-foreground">
                                {{ siteName(one.site_id) }} ·
                                {{ one.last_seen ? `terakhir terhubung ${one.last_seen}` : 'belum pernah terhubung' }}
                            </p>
                            <template v-if="one.serial_number">
                                <p class="text-sm break-all text-muted-foreground">
                                    SN {{ one.serial_number }} ·
                                    {{ one.allowed_networks || 'dari jaringan mana saja' }}
                                </p>
                                <p v-if="!one.allowed_networks" class="text-sm text-destructive">
                                    Jaringan tidak dibatasi: siapa pun yang tahu nomor serinya bisa mengirim absen.
                                </p>
                            </template>
                            <p v-if="one.unknown_pins.length" class="text-sm break-words text-destructive">
                                PIN belum dikenal: {{ one.unknown_pins.join(', ') }}. Isi PIN karyawan di atas, lalu
                                tarik ulang log.
                            </p>
                            <Button
                                v-if="one.serial_number"
                                size="sm"
                                variant="outline"
                                class="mt-2"
                                :disabled="resending.processing"
                                @click="resend(one.id)"
                            >
                                <RefreshCwIcon aria-hidden="true" />
                                Tarik ulang log
                            </Button>
                        </div>
                        <div class="flex shrink-0 gap-1">
                            <Button size="icon-sm" variant="ghost" :aria-label="`Atur ${one.name}`" @click="edit(one)">
                                <Settings2Icon aria-hidden="true" />
                            </Button>
                            <ConfirmDialog
                                :open="removing === one.id"
                                title="Cabut mesin ini?"
                                description="Kirimannya tidak diterima lagi. Absen yang sudah masuk tetap ada."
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
                        </div>
                    </li>
                </ul>
            </CardContent>
        </Card>
        <MachineSettingsDialog
            :name="editedName"
            :form="settings"
            :open="editing !== null"
            @update:open="editing = $event ? editing : null"
            @save="saveSettings"
        />
    </div>
</template>
