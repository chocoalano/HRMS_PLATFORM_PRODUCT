<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { PencilIcon, StarIcon, StarOffIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDate, formatDayOf } from '@/shared/lib/format';
import { candidateRoutes } from '../../api/candidates';
import ApplicationsCard from '../../components/ApplicationsCard.vue';
import CandidateForm from '../../components/CandidateForm.vue';
import ConsentCard from '../../components/ConsentCard.vue';
import CvCard from '../../components/CvCard.vue';
import RetentionCard from '../../components/RetentionCard.vue';
import { useCandidateActions } from '../../composables/useCandidates';
import { phoneShown } from '../../schemas/candidate';
import { candidateStatusLabels, consentState, matchLabels, sourceLabels } from '../../schemas/labels';
import type { CandidateDetail, ConsentText, Keeping } from '../../types/candidate';
import type { Applied, Opening } from '../../types/pipeline';

const props = defineProps<{
    tenant: string;
    candidate: CandidateDetail;
    today: string;
    consent: ConsentText;
    applications: Applied[];
    openings: Opening[];
    retention: Keeping;
}>();

const editing = ref(false);
const { pool, merge, folding, setPool, fold, refusal } = useCandidateActions(props.tenant, () => props.candidate.id);

const foldingName = computed(() => props.candidate.duplicates.find((one) => one.id === folding.value)?.full_name ?? '');

const details = computed(() => [
    { label: 'Email', value: props.candidate.email ?? '-' },
    { label: 'Nomor telepon', value: phoneShown(props.candidate.phone) || '-' },
    { label: 'Tanggal lahir', value: props.candidate.birth_date ? formatDate(props.candidate.birth_date) : '-' },
    { label: 'Sumber', value: sourceLabels[props.candidate.source] },
    { label: 'Catatan sumber', value: props.candidate.source_note || '-' },
    { label: 'Dicatat', value: formatDayOf(props.candidate.created_at) },
]);

const blocked = computed(() => {
    if (props.candidate.status === 'hired') return 'Sudah diterima sebagai karyawan.';

    return props.candidate.consent_covers ? null : 'Catat persetujuan baru sebelum melamarkan ke lowongan.';
});

const guide = {
    id: 'candidate',
    tour: [
        { target: 'data', title: 'Data kandidat', text: 'Kontak hanya tampil di halaman ini. Membukanya tercatat.' },
        { target: 'cv', title: 'CV', text: 'Unggah PDF atau DOCX. Mengunggah lagi menggantikan yang lama.' },
        {
            target: 'persetujuan',
            title: 'Persetujuan data',
            text: 'Catat persetujuan baru bila kandidat menyetujui lagi.',
        },
        {
            target: 'retensi',
            title: 'Penyimpanan data',
            text: 'Sampai kapan data disimpan, dan tempat mencatat permintaan hapus atau cabut persetujuan.',
        },
        {
            target: 'lamaran',
            title: 'Lamaran',
            text: 'Lowongan yang pernah diikuti. Buka salah satu untuk tahap, wawancara, dan penilaiannya.',
        },
    ],
    steps: [
        'Perbaiki data dengan Ubah data. Email dan nomor telepon tidak boleh sama dengan kandidat lain tanpa Anda sadari.',
        'Masukkan ke talent pool kandidat yang ingin Anda hubungi lagi untuk lowongan lain.',
        'Lamarkan ke lowongan yang sedang dibuka dari kartu Lamaran.',
        'Bila ada catatan lain untuk orang yang sama, buka keduanya, lalu gabungkan ke catatan yang ingin dipertahankan.',
        'Unggah CV tanpa kontak bila pewawancara perlu membacanya.',
        'Bila kandidat meminta datanya dihapus atau mencabut persetujuan, catat di kartu Penyimpanan data.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        :title="candidate.full_name"
        description="Data, CV, dan persetujuan satu kandidat."
        :back="{ href: candidateRoutes.page, label: 'Kandidat' }"
    >
        <template #actions>
            <Button variant="outline" @click="editing = true">
                <PencilIcon aria-hidden="true" />
                Ubah data
            </Button>
            <Button
                variant="outline"
                :disabled="pool.processing"
                :aria-busy="pool.processing"
                @click="setPool(!candidate.talent_pool)"
            >
                <Spinner v-if="pool.processing" />
                <StarOffIcon v-else-if="candidate.talent_pool" aria-hidden="true" />
                <StarIcon v-else aria-hidden="true" />
                {{ candidate.talent_pool ? 'Keluarkan dari talent pool' : 'Masukkan ke talent pool' }}
            </Button>
        </template>
    </PageHeader>

    <div class="mb-4 flex flex-wrap items-center gap-2">
        <Badge variant="outline">{{ candidateStatusLabels[candidate.status] }}</Badge>
        <Badge v-if="candidate.talent_pool">Talent pool</Badge>
        <span class="text-sm text-muted-foreground">
            {{ consentState(candidate.consent_until, candidate.consent_covers) }}
        </span>
    </div>

    <Notice v-if="refusal()" tone="danger" class="mb-4">{{ refusal() }}</Notice>

    <Card v-if="candidate.duplicates.length" class="mb-4">
        <CardHeader>
            <h2 class="text-base font-medium">Kemungkinan duplikat</h2>
        </CardHeader>
        <CardContent>
            <ul class="divide-y">
                <li
                    v-for="one in candidate.duplicates"
                    :key="one.id"
                    class="flex flex-wrap items-center justify-between gap-2 py-3 first:pt-0 last:pb-0"
                >
                    <span class="min-w-0 text-sm">
                        <Link
                            :href="candidateRoutes.candidate(one.id)"
                            class="font-medium break-words underline underline-offset-4"
                        >
                            {{ one.full_name }}
                        </Link>
                        <span class="text-muted-foreground"> · {{ matchLabels[one.match] }}</span>
                    </span>
                    <Button variant="outline" size="sm" @click="folding = one.id">Gabungkan ke catatan ini</Button>
                </li>
            </ul>
        </CardContent>
    </Card>

    <div class="mb-4">
        <ApplicationsCard
            :tenant="tenant"
            :candidate="{ id: candidate.id, name: candidate.full_name }"
            :applications="applications"
            :openings="openings"
            :blocked="blocked"
        />
    </div>

    <div class="grid items-start gap-4 lg:grid-cols-2">
        <Card data-tour="data">
            <CardHeader>
                <h2 class="text-base font-medium">Data kandidat</h2>
            </CardHeader>
            <CardContent>
                <dl class="grid gap-3 sm:grid-cols-2">
                    <div v-for="one in details" :key="one.label" class="min-w-0">
                        <dt class="text-xs text-muted-foreground">{{ one.label }}</dt>
                        <dd class="text-sm break-words">{{ one.value }}</dd>
                    </div>
                </dl>
            </CardContent>
        </Card>
        <div class="flex min-w-0 flex-col gap-4">
            <CvCard :tenant="tenant" :id="candidate.id" :cv="candidate.cv" :shared-cv="candidate.shared_cv" />
            <ConsentCard
                :tenant="tenant"
                :today="today"
                :id="candidate.id"
                :consent="consent"
                :records="candidate.consents"
            />
            <RetentionCard
                :tenant="tenant"
                :today="today"
                :id="candidate.id"
                :hired="candidate.status === 'hired'"
                :keeping="retention"
            />
        </div>
    </div>

    <CandidateForm v-model:open="editing" :tenant="tenant" :today="today" :consent="consent" :candidate="candidate" />

    <ConfirmDialog
        :open="folding !== null"
        title="Gabungkan catatan?"
        :description="`Persetujuan ${foldingName} dipindahkan ke sini, CV-nya dipakai bila di sini belum ada, lalu catatan itu dikosongkan. Tindakan ini tidak bisa dibatalkan.`"
        confirm-label="Gabungkan"
        destructive
        :processing="merge.processing"
        @update:open="(open) => !open && (folding = null)"
        @confirm="fold"
    />
</template>
