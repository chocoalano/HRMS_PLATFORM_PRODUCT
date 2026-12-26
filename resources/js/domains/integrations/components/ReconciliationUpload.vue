<script setup lang="ts">
import { PlayIcon, UploadIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { FilePicker } from '@/shared/components/ui/file-picker';
import { Progress } from '@/shared/components/ui/progress';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatNumber } from '@/shared/lib/format';
import { useReconciliationForm } from '../composables/useReconciliation';
import { activeChoices } from '../schemas/reconciliation';
import type { ReconciliationLimits, SubscriptionChoice } from '../types';

/**
 * Checks what HRMS made for a receiver against the list of event ids the receiver gives. The list is read
 * and compared; it is not kept.
 */
const props = defineProps<{
    tenant: string;
    today: string;
    limits: ReconciliationLimits;
    subscriptions: SubscriptionChoice[];
}>();

const { form, problems, run } = useReconciliationForm(props.tenant, props.today, props.limits);
const choices = computed(() => activeChoices(props.subscriptions));
// What the server says of the list is a report by row, and the page says it in full above.
const problem = (field: 'subscription' | 'from' | 'to' | 'file') =>
    problems.value[field] ??
    (field === 'file' ? undefined : (form.errors as Record<string, string | undefined>)[field]);
const size = `${formatNumber(props.limits.max_bytes / (1024 * 1024), { maximumFractionDigits: 0 })} MB`;
</script>

<template>
    <form novalidate class="flex flex-col gap-4" data-tour="unggah" @submit.prevent="run('list')">
        <div class="grid gap-4 sm:grid-cols-2">
            <FormField id="rec-from" v-slot="field" label="Dari tanggal" :error="problem('from')" required>
                <DatePicker
                    id="rec-from"
                    v-model="form.from"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
            <FormField id="rec-to" v-slot="field" label="Sampai tanggal" :error="problem('to')" required>
                <DatePicker
                    id="rec-to"
                    v-model="form.to"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
        </div>
        <p class="text-sm text-muted-foreground">
            Hari menurut zona waktu perusahaan; tanggal akhir ikut dihitung. Satu pemeriksaan membaca paling banyak
            {{ formatNumber(limits.max_ids) }} event.
        </p>

        <div class="flex flex-wrap gap-2">
            <Button type="button" variant="outline" :disabled="form.processing" @click="run('internal')">
                <PlayIcon aria-hidden="true" />
                Periksa internal
            </Button>
        </div>
        <p class="text-sm text-muted-foreground">
            Pemeriksaan internal mencari pengiriman yang seharusnya ada untuk tiap langganan aktif tetapi tidak pernah
            dibuat, lalu membuatnya. Mengulangnya tidak membuat dua.
        </p>

        <div class="flex flex-col gap-4 rounded-lg border p-4">
            <h3 class="text-sm font-medium">Periksa dengan daftar dari penerima</h3>
            <Notice v-if="choices.length === 0" tone="info">
                Belum ada langganan yang aktif untuk diperiksa dengan daftar. Aktifkan atau buat langganan lebih dulu.
            </Notice>
            <FormField
                id="rec-subscription"
                v-slot="field"
                label="Langganan penerima"
                :error="problem('subscription')"
                required
            >
                <OptionSelect
                    id="rec-subscription"
                    v-model="form.subscription"
                    class="w-full"
                    :options="[{ value: '', label: 'Pilih langganan' }, ...choices]"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
            <FormField
                id="rec-file"
                v-slot="field"
                label="Daftar ID event"
                :hint="`Berkas .csv, .xlsx, atau .xls dengan satu kolom berisi ID event (UUID), paling besar ${size} dan ${formatNumber(limits.max_ids)} ID. Baris pertama boleh judul. Satu baris yang salah menolak seluruh berkas, dan berkas tidak disimpan.`"
                :error="problem('file')"
                required
            >
                <FilePicker
                    id="rec-file"
                    v-model="form.file"
                    accept=".csv,.xlsx,.xls"
                    :aria-invalid="field.invalid"
                    :aria-describedby="field.describedby"
                />
            </FormField>
            <Progress v-if="form.progress" :model-value="form.progress.percentage" aria-label="Mengunggah daftar" />
            <Button type="submit" class="w-fit" :disabled="form.processing" :aria-busy="form.processing">
                <Spinner v-if="form.processing" />
                <UploadIcon v-else aria-hidden="true" />
                Periksa dengan daftar
            </Button>
        </div>
    </form>
</template>
