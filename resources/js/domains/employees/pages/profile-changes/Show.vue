<script setup lang="ts">
import { Link, useForm } from '@inertiajs/vue3';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDateTime } from '@/shared/lib/format';
import { employeeRoutes } from '../../api/routes';
import { profileFieldLabels, profileStateLabels, profileValue } from '../../schemas/labels';
import type { ChangeReview } from '../../types';

const props = defineProps<{ tenant: string; change: ChangeReview }>();

const decision = useForm({ tenant: props.tenant, approve: false, note: '' });
const refused = computed(() => (decision.errors as Record<string, string | undefined>).change);
const open = computed(() => props.change.status === 'pending');

function decide(approve: boolean) {
    decision.approve = approve;
    decision.clearErrors();
    decision.post(employeeRoutes.profileChangeDecision(props.change.id), { preserveScroll: true });
}

const guide = computed(() => ({
    id: 'periksa-perubahan-data',
    tour: [
        { target: 'banding', title: 'Bandingkan', text: 'Data yang tercatat sekarang dan yang diajukan.' },
        { target: 'bukti', title: 'Bukti', text: 'Unduh dan cocokkan dengan yang diajukan.' },
        { target: 'putusan', title: 'Keputusan', text: 'Setujui agar langsung berlaku, atau tolak dengan alasan.' },
    ],
    steps: [
        'Cocokkan data yang diajukan dengan buktinya.',
        ...(open.value && !props.change.own
            ? ['Tekan Setujui agar data langsung berlaku, atau isi alasan lalu tekan Tolak.']
            : []),
    ],
}));
</script>

<template>
    <PageHeader
        :title="`Perubahan data ${change.employee}`"
        :description="`${change.employee_number}, diajukan ${formatDateTime(change.created_at)}.`"
        :guide="guide"
    >
        <Button as-child variant="outline">
            <Link :href="employeeRoutes.profileChanges">Kembali</Link>
        </Button>
    </PageHeader>

    <Card data-tour="banding" class="max-w-3xl">
        <CardHeader class="flex flex-wrap items-center justify-between gap-2">
            <h2 class="text-base font-medium">Yang diajukan</h2>
            <Badge :variant="change.status === 'rejected' ? 'destructive' : 'secondary'">
                {{ profileStateLabels[change.status] }}
            </Badge>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <Table>
                <TableHeader>
                    <TableRow>
                        <TableHead>Data</TableHead>
                        <TableHead>Tercatat sekarang</TableHead>
                        <TableHead>Diajukan</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="entry in change.values" :key="entry.field">
                        <TableCell class="whitespace-normal">{{ profileFieldLabels[entry.field] }}</TableCell>
                        <TableCell class="break-all whitespace-normal">
                            <template v-if="entry.current">{{ profileValue(entry.field, entry.current) }}</template>
                            <span v-else class="text-muted-foreground">Belum diisi</span>
                        </TableCell>
                        <TableCell class="font-medium break-all whitespace-normal">
                            {{ profileValue(entry.field, entry.value) }}
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
            <p v-if="change.note" class="text-sm">Alasan penolakan: {{ change.note }}</p>

            <div data-tour="bukti" class="flex flex-wrap items-center gap-2">
                <Button v-if="change.evidence_url" as-child variant="outline" size="sm">
                    <a :href="change.evidence_url">Unduh bukti</a>
                </Button>
                <p v-else class="text-sm text-muted-foreground">Tidak ada bukti yang dilampirkan.</p>
            </div>
        </CardContent>
    </Card>

    <Card v-if="open" data-tour="putusan" class="max-w-3xl">
        <CardHeader>
            <h2 class="text-base font-medium">Keputusan</h2>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <p v-if="change.own" class="text-sm text-muted-foreground">
                Ini pengajuan Anda. Orang lain yang berhak harus memutuskannya.
            </p>
            <template v-else>
                <Notice v-if="refused" tone="danger">{{ refused }}</Notice>
                <FormField
                    id="note"
                    v-slot="field"
                    label="Alasan"
                    hint="Wajib bila ditolak; karyawan membacanya."
                    :error="decision.errors.note"
                >
                    <Textarea
                        id="note"
                        v-model="decision.note"
                        rows="3"
                        maxlength="300"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <div class="flex flex-wrap gap-2">
                    <Button :disabled="decision.processing" @click="decide(true)">Setujui</Button>
                    <Button variant="outline" :disabled="decision.processing" @click="decide(false)">Tolak</Button>
                </div>
            </template>
        </CardContent>
    </Card>
    <Notice v-else-if="refused" tone="danger" class="max-w-3xl">{{ refused }}</Notice>
</template>
