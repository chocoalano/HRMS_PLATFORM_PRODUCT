<script setup lang="ts">
import { DownloadIcon, PlusIcon } from '@lucide/vue';
import { ref, watch } from 'vue';

import FormField from '@/shared/components/layout/FormField.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/shared/components/ui/dialog';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDate } from '@/shared/lib/format';
import { candidateRoutes } from '../api/candidates';
import { useConsentForm } from '../composables/useCandidates';
import { consentMethodChoices, consentMethodLabels } from '../schemas/labels';
import type { ConsentRecord, ConsentText } from '../types/candidate';

const props = defineProps<{
    tenant: string;
    today: string;
    id: number;
    consent: ConsentText;
    records: ConsentRecord[];
}>();

const adding = ref(false);
const { form, errorOf, start, save } = useConsentForm(props.tenant, props.today, () => props.id);
watch(adding, (now) => now && start());
</script>

<template>
    <Card data-tour="persetujuan">
        <CardHeader>
            <h2 class="text-base font-medium">Persetujuan data</h2>
            <CardDescription
                >Berlaku 12 bulan sejak diperoleh untuk dipakai merekrut. Yang terbaru tampil paling
                atas.</CardDescription
            >
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <p v-if="!records.length" class="text-sm text-muted-foreground">Belum ada persetujuan.</p>
            <ul v-else class="divide-y">
                <li v-for="one in records" :key="one.id" class="flex flex-col gap-1 py-3 first:pt-0 last:pb-0">
                    <span class="flex flex-wrap items-center justify-between gap-2 text-sm">
                        <span class="font-medium">{{ consentMethodLabels[one.method] }}</span>
                        <Badge :variant="one.covers ? 'default' : 'destructive'">
                            {{ one.withdrawn ? 'Dicabut' : one.covers ? 'Berlaku' : 'Kedaluwarsa' }}
                        </Badge>
                    </span>
                    <span class="text-sm text-muted-foreground">
                        Diperoleh {{ formatDate(one.obtained_on) }}, berlaku sampai {{ formatDate(one.expires_on) }}.
                        Dicatat oleh {{ one.recorded_by }} ({{ one.text_version }}).
                    </span>
                    <Button v-if="one.has_evidence" as-child variant="link" size="sm" class="h-auto w-fit px-0">
                        <a :href="candidateRoutes.evidence(id, one.id)" download>
                            <DownloadIcon aria-hidden="true" />
                            Unduh bukti
                        </a>
                    </Button>
                </li>
            </ul>
            <Button variant="outline" size="sm" class="w-fit" @click="adding = true">
                <PlusIcon aria-hidden="true" />
                Catat persetujuan baru
            </Button>
        </CardContent>
    </Card>

    <Dialog v-model:open="adding">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Catat persetujuan baru</DialogTitle>
                <DialogDescription class="break-words">
                    Pastikan kandidat menyetujui kalimat ini: “{{ consent.text }}”
                </DialogDescription>
            </DialogHeader>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="save(() => (adding = false))">
                <FormField id="cn-method" v-slot="field" label="Cara diperoleh" :error="errorOf('method')" required>
                    <OptionSelect
                        id="cn-method"
                        v-model="form.method"
                        class="w-full"
                        :options="[{ value: '', label: 'Pilih cara' }, ...consentMethodChoices]"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="cn-obtained"
                    v-slot="field"
                    label="Tanggal persetujuan"
                    :error="errorOf('obtained_on')"
                    required
                >
                    <DatePicker
                        id="cn-obtained"
                        v-model="form.obtained_on"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="cn-evidence"
                    v-slot="field"
                    label="Bukti persetujuan"
                    hint="PDF, PNG, atau JPG, paling besar 5 MB."
                    :error="errorOf('evidence')"
                    :required="form.method === 'uploaded_form'"
                >
                    <FilePicker
                        id="cn-evidence"
                        v-model="form.evidence"
                        accept=".pdf,.png,.jpg,.jpeg"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="button" variant="outline" @click="adding = false">Batal</Button>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Simpan persetujuan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>
</template>
