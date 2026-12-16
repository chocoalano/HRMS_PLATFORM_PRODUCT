<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { KeyRoundIcon, PlusIcon, Settings2Icon, TabletIcon, Trash2Icon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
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
import { OptionSelect } from '@/shared/components/ui/select';
import { useKiosks } from '../composables/useKiosks';
import type { Kiosk, Site } from '../types';

const props = defineProps<{ tenant: string; sites: Site[]; kiosks: Kiosk[]; faceProvider: string }>();

const { kiosk, add, settings, editing, edit, saveSettings, renewal, renewing, renew, removal, removing, remove } =
    useKiosks(props.tenant);

const page = usePage();
const issued = computed(() => page.flash.kiosk_token);
const issuedName = computed(
    () => issued.value?.name || props.kiosks.find((one) => one.id === issued.value?.id)?.name || 'kiosk',
);

const siteOptions = computed(() => [
    { value: '', label: 'Pilih lokasi' },
    ...props.sites.map((one) => ({ value: String(one.id), label: one.name })),
]);
const policyOptions = [
    { value: 'photo', label: 'Simpan foto saja' },
    { value: 'verify', label: 'Cocokkan dengan wajah terdaftar' },
];
const siteName = (id: number) => props.sites.find((one) => one.id === id)?.name ?? 'Lokasi diarsipkan';
const policyName = (policy: Kiosk['face_policy']) =>
    policy === 'verify' ? 'mencocokkan wajah' : 'menyimpan foto sebagai bukti';
const editedName = computed(() => props.kiosks.find((one) => one.id === editing.value)?.name ?? 'kiosk');
const noProvider = computed(() => props.faceProvider === 'none');
</script>

<template>
    <Card data-tour="kiosk">
        <CardHeader>
            <h2 class="text-base font-medium">Kiosk absensi bersama</h2>
            <CardDescription>
                Tablet di satu lokasi yang dipakai bergantian oleh karyawan di sana. Karyawan mengetik PIN mesinnya atau
                menunjukkan kode QR dari aplikasi di ponsel, lalu foto wajahnya diambil. Hanya karyawan yang ditugaskan
                ke lokasi kiosk yang diterima, dan aturan jaringan lokasi berlaku untuk alamat kiosk.
            </CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <Notice v-if="issued" tone="warning" title="Salin token ini sekarang">
                Token untuk {{ issuedName }} tidak ditampilkan lagi. Masukkan ke program kiosk sebagai
                <code>Authorization: Bearer</code>. Kalau hilang, buat token baru; yang lama langsung tidak berlaku.<br />
                Token: <code class="break-all">{{ issued.token }}</code>
            </Notice>
            <Notice v-if="noProvider" tone="info" title="Pencocokan wajah belum aktif">
                Penyedia pengenalan wajah belum dipasang di server, jadi kiosk hanya bisa menyimpan foto sebagai bukti.
            </Notice>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="add">
                <div class="grid items-start gap-4 sm:grid-cols-3">
                    <FormField id="kiosk-name" v-slot="field" label="Nama kiosk" :error="kiosk.errors.name" required>
                        <Input
                            id="kiosk-name"
                            v-model="kiosk.name"
                            autocomplete="off"
                            placeholder="Misalnya Tablet lobi"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="kiosk-site" v-slot="field" label="Lokasi" :error="kiosk.errors.site_id" required>
                        <OptionSelect
                            id="kiosk-site"
                            v-model="kiosk.site_id"
                            class="w-full"
                            :options="siteOptions"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="kiosk-policy" v-slot="field" label="Wajah" :error="kiosk.errors.face_policy">
                        <OptionSelect
                            id="kiosk-policy"
                            v-model="kiosk.face_policy"
                            class="w-full"
                            :options="policyOptions"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <Button type="submit" class="self-start" :disabled="kiosk.processing">
                    <PlusIcon aria-hidden="true" />
                    Tambah kiosk
                </Button>
            </form>
            <Empty v-if="!kiosks.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><TabletIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada kiosk</EmptyTitle>
                    <EmptyDescription>Karyawan tetap bisa absen dari aplikasi atau browser mereka.</EmptyDescription>
                </EmptyHeader>
            </Empty>
            <ul v-else class="divide-y">
                <li v-for="one in kiosks" :key="one.id" class="flex items-start justify-between gap-2 py-3">
                    <div class="min-w-0">
                        <p class="font-medium break-words">{{ one.name }}</p>
                        <p class="text-sm text-muted-foreground">
                            {{ siteName(one.site_id) }} · {{ policyName(one.face_policy) }} ·
                            {{ one.last_seen ? `terakhir terhubung ${one.last_seen}` : 'belum pernah terhubung' }}
                        </p>
                    </div>
                    <div class="flex shrink-0 gap-1">
                        <Button size="icon-sm" variant="ghost" :aria-label="`Atur ${one.name}`" @click="edit(one)">
                            <Settings2Icon aria-hidden="true" />
                        </Button>
                        <ConfirmDialog
                            :open="renewing === one.id"
                            title="Buat token baru?"
                            description="Token lama langsung tidak berlaku. Kiosk ini berhenti menerima absen sampai token baru dimasukkan ke program kiosk."
                            confirm-label="Buat token baru"
                            :processing="renewal.processing"
                            destructive
                            @update:open="renewing = $event ? one.id : null"
                            @confirm="renew(one.id)"
                        >
                            <template #trigger>
                                <Button size="icon-sm" variant="ghost" :aria-label="`Token baru untuk ${one.name}`">
                                    <KeyRoundIcon aria-hidden="true" />
                                </Button>
                            </template>
                        </ConfirmDialog>
                        <ConfirmDialog
                            :open="removing === one.id"
                            title="Arsipkan kiosk ini?"
                            description="Tokennya tidak berlaku lagi. Absen yang sudah masuk tetap ada."
                            confirm-label="Arsipkan"
                            :processing="removal.processing"
                            destructive
                            @update:open="removing = $event ? one.id : null"
                            @confirm="remove(one.id)"
                        >
                            <template #trigger>
                                <Button size="icon-sm" variant="ghost" :aria-label="`Arsipkan ${one.name}`">
                                    <Trash2Icon aria-hidden="true" />
                                </Button>
                            </template>
                        </ConfirmDialog>
                    </div>
                </li>
            </ul>
        </CardContent>
    </Card>

    <Dialog :open="editing !== null" @update:open="editing = $event ? editing : null">
        <DialogContent>
            <DialogHeader>
                <DialogTitle>Atur {{ editedName }}</DialogTitle>
                <DialogDescription
                    >Lokasi kiosk tidak bisa diubah. Daftarkan kiosk baru di lokasi lain.</DialogDescription
                >
            </DialogHeader>
            <form id="kiosk-settings" novalidate class="flex flex-col gap-4" @submit.prevent="saveSettings">
                <FormField
                    id="kiosk-edit-name"
                    v-slot="field"
                    label="Nama kiosk"
                    :error="settings.errors.name"
                    required
                >
                    <Input
                        id="kiosk-edit-name"
                        v-model="settings.name"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="kiosk-edit-policy" v-slot="field" label="Wajah" :error="settings.errors.face_policy">
                    <OptionSelect
                        id="kiosk-edit-policy"
                        v-model="settings.face_policy"
                        class="w-full"
                        :options="policyOptions"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
            </form>
            <DialogFooter>
                <Button type="submit" form="kiosk-settings" :disabled="settings.processing">
                    {{ settings.processing ? 'Menyimpan…' : 'Simpan' }}
                </Button>
            </DialogFooter>
        </DialogContent>
    </Dialog>
</template>
