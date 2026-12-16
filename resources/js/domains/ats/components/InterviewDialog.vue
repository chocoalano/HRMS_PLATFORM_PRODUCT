<script setup lang="ts">
import { PlusIcon, Trash2Icon } from '@lucide/vue';
import { computed, watch } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PeoplePicker from '@/shared/components/layout/PeoplePicker.vue';
import { Button } from '@/shared/components/ui/button';
import { DatePicker } from '@/shared/components/ui/date-picker';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { Input } from '@/shared/components/ui/input';
import { Spinner } from '@/shared/components/ui/spinner';
import { Textarea } from '@/shared/components/ui/textarea';
import { timeZone, zoneAbbreviation } from '@/shared/lib/format';
import { useInterviewForm } from '../composables/usePipeline';
import { cannotScore } from '../schemas/pipeline';
import type { Panelist } from '../types/pipeline';

const props = defineProps<{ tenant: string; application: number; candidate: string; panel: Panelist[] }>();
const open = defineModel<boolean>('open', { default: false });

const { form, errorOf, refusal, start, save } = useInterviewForm(props.tenant, () => props.application);
const unable = computed(() => cannotScore(props.panel, form.interviewers));
const zone = computed(() => `${zoneAbbreviation(new Date())} (${timeZone()})`);
const weights = computed(() => form.criteria.reduce((sum, one) => sum + (Number(one.weight) || 0), 0));

watch(open, (now) => now && start());
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>Jadwalkan wawancara</DialogTitle>
                <DialogDescription>
                    {{ candidate }}. Pewawancara diberi tahu lewat lonceng; kandidat tidak dikirimi apa pun.
                </DialogDescription>
            </DialogHeader>
            <Notice v-if="refusal" tone="danger">{{ refusal }}</Notice>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="save(() => (open = false))">
                <FormField id="iv-date" v-slot="field" label="Tanggal" :error="errorOf('date')" required>
                    <DatePicker
                        id="iv-date"
                        v-model="form.date"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="grid gap-4 sm:grid-cols-2">
                    <FormField
                        id="iv-starts"
                        v-slot="field"
                        label="Jam mulai"
                        :hint="`Waktu ${zone}, contoh 09:00.`"
                        :error="errorOf('starts')"
                        required
                    >
                        <Input
                            id="iv-starts"
                            v-model="form.starts"
                            inputmode="numeric"
                            maxlength="5"
                            autocomplete="off"
                            placeholder="09:00"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField id="iv-ends" v-slot="field" label="Jam selesai" :error="errorOf('ends')" required>
                        <Input
                            id="iv-ends"
                            v-model="form.ends"
                            inputmode="numeric"
                            maxlength="5"
                            autocomplete="off"
                            placeholder="10:00"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                </div>
                <FormField id="iv-place" v-slot="field" label="Tempat atau tautan" :error="errorOf('place')" required>
                    <Input
                        id="iv-place"
                        v-model="form.place"
                        maxlength="200"
                        autocomplete="off"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="iv-note"
                    v-slot="field"
                    label="Catatan untuk pewawancara"
                    hint="Ikut tertulis di berkas undangan kalender. Jangan tulis kontak kandidat."
                    :error="errorOf('note')"
                >
                    <Textarea
                        id="iv-note"
                        v-model="form.note"
                        maxlength="1000"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>

                <div class="flex flex-col gap-2">
                    <p class="text-sm font-medium">
                        Kriteria penilaian <span class="text-muted-foreground">(wajib)</span>
                    </p>
                    <ul class="flex flex-col gap-2">
                        <li v-for="(one, index) in form.criteria" :key="index" class="flex items-center gap-2">
                            <Input
                                v-model="one.name"
                                maxlength="100"
                                class="min-w-0 flex-1"
                                :aria-label="`Nama kriteria ${index + 1}`"
                            />
                            <Input
                                v-model.number="one.weight"
                                inputmode="numeric"
                                maxlength="3"
                                class="w-20"
                                :aria-label="`Bobot kriteria ${index + 1}`"
                            />
                            <Button
                                type="button"
                                variant="ghost"
                                size="icon-sm"
                                :aria-label="`Hapus kriteria ${index + 1}`"
                                :disabled="form.criteria.length <= 1"
                                @click="form.criteria.splice(index, 1)"
                            >
                                <Trash2Icon aria-hidden="true" />
                            </Button>
                        </li>
                    </ul>
                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <Button
                            type="button"
                            variant="outline"
                            size="sm"
                            :disabled="form.criteria.length >= 10"
                            @click="form.criteria.push({ name: '', weight: 10 })"
                        >
                            <PlusIcon aria-hidden="true" />
                            Tambah kriteria
                        </Button>
                        <span class="text-sm text-muted-foreground">Total bobot {{ weights }}</span>
                    </div>
                    <p v-if="errorOf('criteria')" class="text-sm text-destructive">{{ errorOf('criteria') }}</p>
                </div>

                <FormField id="iv-panel" v-slot="field" label="Pewawancara" :error="errorOf('interviewers')" required>
                    <div :aria-describedby="field.describedby">
                        <PeoplePicker id="iv-panel" v-model="form.interviewers" :people="panel" />
                    </div>
                </FormField>
                <Notice v-if="unable.length" tone="warning">
                    Belum bisa mengisi penilaian: {{ unable.join(', ') }}. Beri akun dan izin "menilai kandidat" di
                    halaman Izin.
                </Notice>
                <DialogFooter>
                    <Button type="button" variant="outline" @click="open = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Jadwalkan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
