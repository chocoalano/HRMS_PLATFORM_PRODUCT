<script setup lang="ts">
import { ScanFaceIcon, Trash2Icon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { useFaces } from '../composables/useKiosks';
import type { EnrolledFace, PersonChoice } from '../types';

const props = defineProps<{ tenant: string; people: PersonChoice[]; faces: EnrolledFace[]; faceProvider: string }>();

const { face, enroll, removal, removing, remove } = useFaces(props.tenant);

const personOptions = computed(() => [
    { value: '', label: 'Pilih karyawan' },
    ...props.people.map((one) => ({ value: String(one.id), label: `${one.number} · ${one.name}` })),
]);
const noProvider = computed(() => props.faceProvider === 'none');
</script>

<template>
    <Card data-tour="wajah">
        <CardHeader>
            <h2 class="text-base font-medium">Wajah acuan karyawan</h2>
            <CardDescription>
                Kiosk yang diatur mencocokkan wajah membandingkan foto saat absen dengan wajah acuan ini. Yang disimpan
                hanya data acuan dari penyedia pengenalan wajah, bukan fotonya. Karyawan harus setuju wajahnya disimpan,
                dan Anda bisa menghapusnya kapan saja. Wajah acuan tidak terhapus otomatis saat karyawan berhenti
                bekerja, jadi hapus sendiri.
            </CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <Notice v-if="noProvider" tone="info" title="Penyedia pengenalan wajah belum dipasang">
                Wajah acuan baru bisa didaftarkan setelah server memakai penyedia pengenalan wajah.
            </Notice>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="enroll">
                <div class="grid items-start gap-4 sm:grid-cols-2">
                    <FormField
                        id="face-employee"
                        v-slot="field"
                        label="Karyawan"
                        :error="face.errors.employee_id"
                        required
                    >
                        <OptionSelect
                            id="face-employee"
                            v-model="face.employee_id"
                            class="w-full"
                            :options="personOptions"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="face-photo"
                        v-slot="field"
                        label="Foto wajah"
                        hint="JPG atau PNG, paling besar 3 MB, wajah menghadap kamera."
                        :error="face.errors.photo"
                        required
                    >
                        <FilePicker
                            id="face-photo"
                            v-model="face.photo"
                            accept="image/jpeg,image/png"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <FormField id="face-consent" v-slot="field" label="Persetujuan" :error="face.errors.consent" required>
                    <div class="flex items-start gap-2">
                        <Checkbox
                            id="face-consent"
                            :model-value="face.consent"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                            @update:model-value="face.consent = $event === true"
                        />
                        <Label for="face-consent" class="font-normal">
                            Karyawan ini sudah setuju wajahnya disimpan untuk mencocokkan absen. Persetujuan dicatat
                            atas nama Anda.
                        </Label>
                    </div>
                </FormField>
                <Button type="submit" class="self-start" :disabled="face.processing || noProvider">
                    {{ face.processing ? 'Menyimpan…' : 'Simpan wajah' }}
                </Button>
            </form>
            <Empty v-if="!faces.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><ScanFaceIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada wajah acuan</EmptyTitle>
                    <EmptyDescription>
                        Karyawan tanpa wajah acuan tetap bisa absen di kiosk, tetapi absennya menunggu tinjauan.
                    </EmptyDescription>
                </EmptyHeader>
            </Empty>
            <ul v-else class="divide-y">
                <li v-for="one in faces" :key="one.employee_id" class="flex items-center justify-between gap-2 py-2">
                    <p class="min-w-0 break-words">
                        <span class="font-medium">{{ one.employee }}</span>
                        <span class="text-muted-foreground"> {{ one.number }} · didaftarkan {{ one.enrolled_at }}</span>
                    </p>
                    <ConfirmDialog
                        :open="removing === one.employee_id"
                        title="Hapus wajah acuan?"
                        description="Absen berikutnya di kiosk yang mencocokkan wajah akan menunggu tinjauan sampai wajahnya didaftarkan lagi."
                        confirm-label="Hapus"
                        :processing="removal.processing"
                        destructive
                        @update:open="removing = $event ? one.employee_id : null"
                        @confirm="remove(one.employee_id)"
                    >
                        <template #trigger>
                            <Button size="icon-sm" variant="ghost" :aria-label="`Hapus wajah ${one.employee}`">
                                <Trash2Icon aria-hidden="true" />
                            </Button>
                        </template>
                    </ConfirmDialog>
                </li>
            </ul>
        </CardContent>
    </Card>
</template>
