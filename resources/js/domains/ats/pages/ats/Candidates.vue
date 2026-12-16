<script setup lang="ts">
import { Link, router, usePage } from '@inertiajs/vue3';
import { ContactRoundIcon, PlusIcon, SearchIcon, UploadIcon } from '@lucide/vue';
import { computed, onMounted, ref, watch } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent } from '@/shared/components/ui/card';
import {
    Empty,
    EmptyContent,
    EmptyDescription,
    EmptyHeader,
    EmptyMedia,
    EmptyTitle,
} from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { formatNumber } from '@/shared/lib/format';
import { candidateRoutes } from '../../api/candidates';
import CandidateForm from '../../components/CandidateForm.vue';
import { useCandidateList } from '../../composables/useCandidates';
import { candidateStatusLabels, consentState, sourceChoices, sourceLabels } from '../../schemas/labels';
import type { CandidatePage, ConsentText } from '../../types/candidate';

const props = defineProps<{
    tenant: string;
    candidates: CandidatePage;
    filters: { source: string | null; status: string | null; talent_pool: boolean | null };
    search: string | null;
    today: string;
    consent: ConsentText;
}>();

const writing = ref(false);
const { query, show, clear, narrowed } = useCandidateList(props.tenant, () => props);

// A search is answered at its own address, which cannot be opened again: a refresh there would
// fail. Put the list's address back without asking the server.
const page = usePage();
function keepAddress() {
    if (page.url.startsWith(candidateRoutes.searches)) {
        router.replace({ url: candidateRoutes.page, preserveState: true, preserveScroll: true });
    }
}
onMounted(keepAddress);
watch(() => page.url, keepAddress);

function pick(field: 'source' | 'status' | 'talent_pool', value: string) {
    query[field] = value;
    show();
}

const statusChoices = computed(() => [
    { value: 'all', label: 'Semua status' },
    ...Object.entries(candidateStatusLabels)
        .filter(([value]) => value !== 'anonymized')
        .map(([value, label]) => ({ value, label })),
]);

const guide = {
    id: 'candidates',
    tour: [
        {
            target: 'tambah',
            title: 'Tambah kandidat',
            text: 'Catat satu orang beserta persetujuannya, atau impor banyak sekaligus dari berkas.',
        },
        {
            target: 'cari',
            title: 'Cari dan saring',
            text: 'Cari nama, atau ketik email atau nomor telepon secara lengkap. Saring menurut sumber dan status.',
        },
        {
            target: 'daftar',
            title: 'Daftar kandidat',
            text: 'Buka salah satu untuk melihat kontak, CV, dan persetujuannya.',
        },
    ],
    steps: [
        'Tambah kandidat satu per satu dengan Tambah kandidat, atau banyak sekaligus dengan Impor berkas.',
        'Email dan nomor telepon disimpan terenkripsi, jadi hanya bisa dicari persis, bukan sebagian.',
        'Persetujuan berlaku 12 bulan. Catat yang baru dari halaman kandidat.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Kandidat"
        description="Orang yang melamar atau ditawari kerja, beserta CV dan persetujuannya."
    >
        <template #actions>
            <div class="flex flex-wrap gap-2" data-tour="tambah">
                <Button as-child variant="outline">
                    <Link :href="candidateRoutes.imports">
                        <UploadIcon aria-hidden="true" />
                        Impor berkas
                    </Link>
                </Button>
                <Button @click="writing = true">
                    <PlusIcon aria-hidden="true" />
                    Tambah kandidat
                </Button>
            </div>
        </template>
    </PageHeader>

    <div data-tour="cari" class="mb-4 flex flex-col gap-3">
        <form role="search" class="flex gap-2" @submit.prevent="show()">
            <Input
                v-model="query.q"
                type="search"
                maxlength="100"
                autocomplete="off"
                class="bg-background sm:max-w-sm"
                aria-label="Cari nama, email, atau nomor telepon"
                placeholder="Cari nama, email, atau telepon"
            />
            <Button type="submit" variant="outline">
                <SearchIcon aria-hidden="true" />
                Cari
            </Button>
        </form>
        <div class="grid gap-2 sm:flex sm:flex-wrap">
            <OptionSelect
                class="w-full sm:w-52"
                aria-label="Sumber"
                :model-value="query.source"
                :options="[{ value: 'all', label: 'Semua sumber' }, ...sourceChoices]"
                @update:model-value="pick('source', $event)"
            />
            <OptionSelect
                class="w-full sm:w-44"
                aria-label="Status"
                :model-value="query.status"
                :options="statusChoices"
                @update:model-value="pick('status', $event)"
            />
            <OptionSelect
                class="w-full sm:w-44"
                aria-label="Talent pool"
                :model-value="query.talent_pool"
                :options="[
                    { value: 'all', label: 'Semua kandidat' },
                    { value: 'yes', label: 'Di talent pool' },
                    { value: 'no', label: 'Di luar talent pool' },
                ]"
                @update:model-value="pick('talent_pool', $event)"
            />
        </div>
    </div>

    <Card data-tour="daftar">
        <CardContent>
            <Empty v-if="!candidates.total && narrowed()">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><SearchIcon /></EmptyMedia>
                    <EmptyTitle>Tidak ada kandidat yang cocok</EmptyTitle>
                    <EmptyDescription>
                        Periksa ejaannya. Email dan nomor telepon harus ditulis lengkap.
                    </EmptyDescription>
                </EmptyHeader>
                <EmptyContent>
                    <Button variant="outline" @click="clear">Tampilkan semua kandidat</Button>
                </EmptyContent>
            </Empty>
            <Empty v-else-if="!candidates.total">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><ContactRoundIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada kandidat</EmptyTitle>
                    <EmptyDescription>Tambahkan kandidat satu per satu, atau impor dari berkas.</EmptyDescription>
                </EmptyHeader>
            </Empty>
            <ul v-else class="divide-y">
                <li v-for="one in candidates.data" :key="one.id" class="py-3 first:pt-0 last:pb-0">
                    <Link
                        :href="candidateRoutes.candidate(one.id)"
                        class="flex flex-col gap-1 rounded-md p-1 outline-none hover:bg-muted/50 focus-visible:ring-3 focus-visible:ring-ring/50"
                    >
                        <span class="flex flex-wrap items-center justify-between gap-2">
                            <span class="min-w-0 font-medium break-words">{{ one.full_name }}</span>
                            <span class="flex flex-wrap gap-1">
                                <Badge v-if="one.talent_pool">Talent pool</Badge>
                                <Badge variant="outline">{{ candidateStatusLabels[one.status] }}</Badge>
                            </span>
                        </span>
                        <span class="text-sm break-words text-muted-foreground">
                            {{ sourceLabels[one.source] }} · {{ one.has_cv ? 'Ada CV' : 'Tanpa CV' }} ·
                            {{ consentState(one.consent_until, one.consent_covers) }}
                        </span>
                    </Link>
                </li>
            </ul>
        </CardContent>
    </Card>

    <footer v-if="candidates.total" class="mt-4 flex flex-wrap items-center justify-between gap-3 px-1">
        <p class="text-sm text-muted-foreground">
            Menampilkan {{ formatNumber(candidates.from ?? 0) }}–{{ formatNumber(candidates.to ?? 0) }} dari
            {{ formatNumber(candidates.total) }} kandidat
        </p>
        <nav v-if="candidates.last_page > 1" aria-label="Halaman daftar kandidat" class="flex gap-2">
            <Button
                variant="outline"
                size="sm"
                :disabled="candidates.current_page <= 1"
                @click="show(candidates.current_page - 1)"
            >
                Sebelumnya
            </Button>
            <Button
                variant="outline"
                size="sm"
                :disabled="candidates.current_page >= candidates.last_page"
                @click="show(candidates.current_page + 1)"
            >
                Berikutnya
            </Button>
        </nav>
    </footer>

    <CandidateForm v-model:open="writing" :tenant="tenant" :today="today" :consent="consent" />
</template>
