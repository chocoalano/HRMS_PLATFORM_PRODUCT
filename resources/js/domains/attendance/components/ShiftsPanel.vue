<script setup lang="ts">
import { ArchiveIcon, ClockIcon, PencilIcon, PlusIcon } from '@lucide/vue';
import { computed } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { useShifts } from '../composables/useShifts';
import type { Shift } from '../types';

const props = defineProps<{ tenant: string; shifts: Shift[] }>();

const { editing, form, start, save, removal, archiving, archive } = useShifts(props.tenant);
const refused = computed(() => (removal.errors as Record<string, string | undefined>).shift);
</script>

<template>
    <Notice v-if="refused" tone="danger" class="mb-6">{{ refused }}</Notice>

    <Card class="max-w-3xl">
        <CardHeader class="flex flex-wrap items-center justify-between gap-2">
            <div>
                <h2 class="text-base font-medium">Pola shift</h2>
                <p class="text-sm text-muted-foreground">Jam kerja yang dipakai saat menyusun roster.</p>
            </div>
            <Button v-if="editing === null" size="sm" @click="start()">
                <PlusIcon aria-hidden="true" />
                Tambah shift
            </Button>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <form
                v-if="editing !== null"
                novalidate
                class="flex flex-col gap-4 rounded-lg border p-4"
                @submit.prevent="save"
            >
                <div class="grid gap-4 sm:grid-cols-[1fr_2fr]">
                    <FormField id="shift-code" v-slot="field" label="Kode" :error="form.errors.code" required>
                        <Input
                            id="shift-code"
                            v-model="form.code"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="shift-name" v-slot="field" label="Nama shift" :error="form.errors.name" required>
                        <Input
                            id="shift-name"
                            v-model="form.name"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField
                        id="shift-starts"
                        v-slot="field"
                        label="Jam mulai"
                        hint="Format JJ:MM, contoh 08:00."
                        :error="form.errors.starts"
                        required
                    >
                        <Input
                            id="shift-starts"
                            v-model="form.starts"
                            inputmode="numeric"
                            placeholder="08:00"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="shift-ends"
                        v-slot="field"
                        label="Jam selesai"
                        hint="Lebih awal dari jam mulai berarti lewat tengah malam."
                        :error="form.errors.ends"
                        required
                    >
                        <Input
                            id="shift-ends"
                            v-model="form.ends"
                            inputmode="numeric"
                            placeholder="17:00"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="shift-break"
                        v-slot="field"
                        label="Istirahat (menit)"
                        :error="form.errors.break_minutes"
                        required
                    >
                        <Input
                            id="shift-break"
                            v-model="form.break_minutes"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        id="shift-tolerance"
                        v-slot="field"
                        label="Toleransi terlambat (menit)"
                        :error="form.errors.tolerance_minutes"
                        required
                    >
                        <Input
                            id="shift-tolerance"
                            v-model="form.tolerance_minutes"
                            inputmode="numeric"
                            autocomplete="off"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <div class="flex flex-wrap gap-2">
                    <Button type="submit" :disabled="form.processing">
                        {{ form.processing ? 'Menyimpan…' : 'Simpan shift' }}
                    </Button>
                    <Button type="button" variant="outline" :disabled="form.processing" @click="editing = null">
                        Tidak jadi
                    </Button>
                </div>
            </form>

            <Empty v-if="!shifts.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><ClockIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada pola shift</EmptyTitle>
                    <EmptyDescription>
                        Tambahkan jam kerja, misalnya Pagi 08:00–17:00, lalu pasang di roster.
                    </EmptyDescription>
                </EmptyHeader>
            </Empty>
            <ul v-else class="divide-y">
                <li v-for="one in shifts" :key="one.id" class="flex flex-wrap items-center justify-between gap-2 py-2">
                    <div class="min-w-0">
                        <p class="flex flex-wrap items-center gap-2 font-medium break-words">
                            {{ one.name }}
                            <Badge variant="outline">{{ one.code }}</Badge>
                            <Badge v-if="one.overnight" variant="secondary">Lewat tengah malam</Badge>
                        </p>
                        <p class="text-sm text-muted-foreground">
                            {{ one.starts }}–{{ one.ends }} · istirahat {{ one.break_minutes }} menit · toleransi
                            {{ one.tolerance_minutes }} menit
                        </p>
                    </div>
                    <div class="flex gap-1">
                        <Button size="icon-sm" variant="ghost" :aria-label="`Ubah ${one.name}`" @click="start(one)">
                            <PencilIcon aria-hidden="true" />
                        </Button>
                        <ConfirmDialog
                            :open="archiving === one.id"
                            title="Arsipkan shift ini?"
                            description="Shift tidak bisa dipasang lagi. Jadwal yang sudah dibuat tetap berlaku."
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
