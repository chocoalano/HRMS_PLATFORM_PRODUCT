<script setup lang="ts">
import { EraserIcon } from '@lucide/vue';
import { computed, ref, watch } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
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
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDate } from '@/shared/lib/format';
import { useDataRequests } from '../composables/useReports';
import { consentMethodChoices, consentMethodLabels } from '../schemas/labels';
import { keepingSentence, requestKindChoices, requestKindLabels, requestState } from '../schemas/report';
import type { Keeping } from '../types/candidate';

const props = defineProps<{ tenant: string; today: string; id: number; hired: boolean; keeping: Keeping }>();

const adding = ref(false);
const cancelling = ref<number | null>(null);
const { form, cancellation, errorOf, start, save, cancel } = useDataRequests(props.tenant, props.today, () => props.id);
watch(adding, (now) => now && start());

const waiting = computed(() => props.keeping.requests.some((one) => one.state === 'waiting'));
</script>

<template>
    <Card data-tour="retensi">
        <CardHeader>
            <h2 class="text-base font-medium">Penyimpanan data</h2>
            <CardDescription>{{ keepingSentence(keeping, hired) }}</CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <ul v-if="keeping.requests.length" class="divide-y">
                <li v-for="one in keeping.requests" :key="one.id" class="flex flex-col gap-1 py-3 first:pt-0 last:pb-0">
                    <span class="flex flex-wrap items-center justify-between gap-2 text-sm">
                        <span class="font-medium">{{ requestKindLabels[one.kind] }}</span>
                        <Badge :variant="one.state === 'waiting' ? 'destructive' : 'outline'">
                            {{ requestState(one) }}
                        </Badge>
                    </span>
                    <span class="text-sm text-muted-foreground">
                        Diterima {{ formatDate(one.received_on) }} ({{ consentMethodLabels[one.method] }}). Dicatat oleh
                        {{ one.recorded_by }}.
                    </span>
                    <Button
                        v-if="one.state === 'waiting'"
                        variant="outline"
                        size="sm"
                        class="w-fit"
                        @click="cancelling = one.id"
                    >
                        Batalkan catatan ini
                    </Button>
                </li>
            </ul>
            <Button v-if="!waiting" variant="outline" size="sm" class="w-fit" @click="adding = true">
                <EraserIcon aria-hidden="true" />
                Catat permintaan kandidat
            </Button>
        </CardContent>
    </Card>

    <Dialog v-model:open="adding">
        <DialogContent class="max-h-[90dvh] overflow-y-auto sm:max-w-lg">
            <DialogHeader>
                <DialogTitle>Catat permintaan kandidat</DialogTitle>
                <DialogDescription>
                    Persetujuan datanya langsung tidak berlaku, lamaran yang berjalan diakhiri, dan wawancara serta
                    offer yang masih hidup dibatalkan. Data dan berkasnya dibuang pada jalannya retensi berikutnya dan
                    tidak bisa dikembalikan.
                </DialogDescription>
            </DialogHeader>
            <form novalidate class="flex flex-col gap-4" @submit.prevent="save(() => (adding = false))">
                <FormField id="dr-kind" v-slot="field" label="Permintaan" :error="errorOf('kind')" required>
                    <OptionSelect
                        id="dr-kind"
                        v-model="form.kind"
                        class="w-full"
                        :options="[{ value: '', label: 'Pilih permintaan' }, ...requestKindChoices]"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="dr-method" v-slot="field" label="Cara diterima" :error="errorOf('method')" required>
                    <OptionSelect
                        id="dr-method"
                        v-model="form.method"
                        class="w-full"
                        :options="[{ value: '', label: 'Pilih cara' }, ...consentMethodChoices]"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="dr-received"
                    v-slot="field"
                    label="Tanggal diterima"
                    :error="errorOf('received_on')"
                    required
                >
                    <DatePicker
                        id="dr-received"
                        v-model="form.received_on"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <DialogFooter>
                    <Button type="button" variant="outline" @click="adding = false">Batal</Button>
                    <Button
                        type="submit"
                        variant="destructive"
                        :disabled="form.processing"
                        :aria-busy="form.processing"
                    >
                        <Spinner v-if="form.processing" />
                        Catat permintaan
                    </Button>
                </DialogFooter>
            </form>
        </DialogContent>
    </Dialog>

    <ConfirmDialog
        :open="cancelling !== null"
        title="Batalkan catatan permintaan?"
        description="Hanya untuk permintaan yang salah dicatat. Persetujuan berlaku lagi; lamaran, wawancara, dan offer yang sudah diakhiri tetap berakhir."
        confirm-label="Batalkan catatan"
        :processing="cancellation.processing"
        @update:open="(open) => !open && (cancelling = null)"
        @confirm="cancelling !== null && cancel(cancelling, () => (cancelling = null))"
    />
</template>
