<script setup lang="ts">
import { DownloadIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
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
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDateTime } from '@/shared/lib/format';
import { analyticsRoutes } from '../api/routes';
import { useExportRequest } from '../composables/useExports';
import { exportStatusLabels, exportStatusTones, formatLabels } from '../schemas/labels';
import { canDownload, exportRule, standing } from '../schemas/report';
import type { Can, Classification, Export } from '../types';
import ClassificationBadge from './ClassificationBadge.vue';

/**
 * Asking for the file of a run, and taking it. What the class of the report asks is said before it is
 * asked; a file that can no longer be taken has no button.
 */
const props = withDefaults(
    defineProps<{
        tenant: string;
        runId: string;
        reportClass: Classification;
        /** What the tenant decided for rows about people that are not money. */
        needsApprovalWhenConfidential: boolean;
        can: Can;
        exports: Export[];
        errors?: Record<string, string | undefined>;
        /** The moment the page is drawn at, in milliseconds. */
        now?: number;
    }>(),
    { errors: () => ({}), now: () => Date.now() },
);

const open = defineModel<boolean>('open', { default: false });

const { form, request } = useExportRequest(props.tenant, props.runId);

const rule = computed(() => exportRule(props.reportClass, props.needsApprovalWhenConfidential));
/** A count needs only the right to look; the rows of people and money need the right to export. */
const allowed = computed(() => props.reportClass === 'internal' || props.can.export);
const problem = (field: string) => props.errors[field] ?? (form.errors as Record<string, string | undefined>)[field];
</script>

<template>
    <Dialog v-model:open="open">
        <DialogContent class="max-h-[90svh] overflow-y-auto sm:max-w-xl">
            <DialogHeader>
                <DialogTitle>Ekspor berkas run</DialogTitle>
                <DialogDescription>{{ rule.text }}</DialogDescription>
            </DialogHeader>

            <p class="flex items-center gap-2 text-sm">
                Kelas berkas
                <ClassificationBadge :value="reportClass" />
            </p>

            <Notice v-if="problem('export')" tone="danger">{{ problem('export') }}</Notice>
            <Notice v-if="!allowed" tone="warning">
                Anda tidak punya izin mengekspor berkas berkelas ini. Minta pengelola akses memberi Anda izin ekspor
                analytics.
            </Notice>
            <form v-else class="flex flex-col gap-4" @submit.prevent="request">
                <FormField
                    id="export-purpose"
                    v-slot="field"
                    label="Tujuan"
                    :required="rule.purpose"
                    :error="problem('purpose')"
                    hint="Untuk apa berkas ini dipakai. Tujuan dicatat di log ekspor dan ikut dicetak pada berkas."
                >
                    <Textarea
                        id="export-purpose"
                        v-model="form.purpose"
                        maxlength="200"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="export-format" label="Format" :error="problem('format')">
                    <OptionSelect
                        id="export-format"
                        v-model="form.format"
                        :options="Object.entries(formatLabels).map(([value, label]) => ({ value, label }))"
                    />
                </FormField>
                <Notice tone="info">
                    Berkas diberi watermark berisi nama, surel, waktu, tujuan, dan ID run Anda. Watermark tidak mencegah
                    penyalinan; ia hanya membuat berkas yang bocor dapat ditelusuri ke satu pengunduhan.
                </Notice>
                <DialogFooter>
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        Ajukan ekspor
                    </Button>
                </DialogFooter>
            </form>

            <section v-if="exports.length" aria-labelledby="export-list" class="flex flex-col gap-2 border-t pt-4">
                <h3 id="export-list" class="text-sm font-medium">Permintaan untuk run ini</h3>
                <ul class="flex flex-col gap-2">
                    <li v-for="one in exports" :key="one.id" class="flex flex-wrap items-center gap-2 text-sm">
                        <Badge :variant="exportStatusTones[standing(one, now)]">
                            {{ exportStatusLabels[standing(one, now)] }}
                        </Badge>
                        <span class="text-muted-foreground">{{ formatLabels[one.format] }}</span>
                        <span v-if="one.purpose" class="min-w-0 flex-1 truncate">{{ one.purpose }}</span>
                        <span
                            v-if="standing(one, now) === 'approved' && one.expires_at"
                            class="text-xs text-muted-foreground"
                        >
                            berlaku sampai {{ formatDateTime(one.expires_at) }}
                        </span>
                        <Button v-if="canDownload(one, now)" as-child size="sm" class="ml-auto">
                            <a :href="analyticsRoutes.file(runId, one.id)">
                                <DownloadIcon aria-hidden="true" />
                                Unduh
                            </a>
                        </Button>
                    </li>
                </ul>
            </section>
        </DialogContent>
    </Dialog>
</template>
