<script setup lang="ts">
import { Link, router } from '@inertiajs/vue3';
import { PlusIcon, StarIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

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
import { formatNumber } from '@/shared/lib/format';
import { candidateRoutes } from '../../api/candidates';
import { pipelineRoutes } from '../../api/pipeline';
import ApplyDialog from '../../components/ApplyDialog.vue';
import { consentState, sourceLabels } from '../../schemas/labels';
import { applicationStatusLabels, openingsFor } from '../../schemas/pipeline';
import type { Opening, TalentPage } from '../../types/pipeline';

const props = defineProps<{ tenant: string; candidates: TalentPage; openings: Opening[] }>();

const applying = ref<number | null>(null);
const chosen = computed(() => props.candidates.data.find((one) => one.id === applying.value));
const available = computed(() => (chosen.value ? openingsFor(props.openings, chosen.value.applications) : []));

const show = (page: number) => router.get(pipelineRoutes.talentPool, { page }, { preserveScroll: true });

/** Why someone cannot be put forward now, when they cannot. */
function blocked(one: TalentPage['data'][number]): string | null {
    if (one.status === 'hired') return 'Sudah diterima sebagai karyawan.';

    return one.consent_covers ? null : 'Catat persetujuan baru sebelum melamarkan.';
}

const guide = {
    id: 'talent-pool',
    tour: [
        {
            target: 'daftar',
            title: 'Daftar talent pool',
            text: 'Kandidat yang ingin dihubungi lagi, beserta lowongan yang pernah diikutinya.',
        },
    ],
    steps: [
        'Tambahkan orang ke talent pool dari halaman kandidatnya.',
        'Lamarkan ke lowongan lain yang sedang dibuka bila persetujuan datanya masih berlaku.',
    ],
};
</script>

<template>
    <PageHeader :guide="guide" title="Talent pool" description="Kandidat yang disimpan untuk lowongan berikutnya." />

    <Card data-tour="daftar">
        <CardContent>
            <Empty v-if="!candidates.data.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><StarIcon /></EmptyMedia>
                    <EmptyTitle>Talent pool masih kosong</EmptyTitle>
                    <EmptyDescription>
                        Buka halaman seorang kandidat, lalu pilih Masukkan ke talent pool.
                    </EmptyDescription>
                </EmptyHeader>
                <EmptyContent>
                    <Button as-child variant="outline">
                        <Link :href="candidateRoutes.page">Buka daftar kandidat</Link>
                    </Button>
                </EmptyContent>
            </Empty>
            <ul v-else class="divide-y">
                <li
                    v-for="one in candidates.data"
                    :key="one.id"
                    class="flex flex-col gap-2 py-3 first:pt-0 last:pb-0 sm:flex-row sm:items-start sm:justify-between"
                >
                    <div class="flex min-w-0 flex-col gap-1">
                        <Link
                            :href="candidateRoutes.candidate(one.id)"
                            class="font-medium break-words underline-offset-4 hover:underline"
                        >
                            {{ one.full_name }}
                        </Link>
                        <span class="text-sm break-words text-muted-foreground">
                            {{ sourceLabels[one.source] }} · {{ consentState(one.consent_until, one.consent_covers) }}
                        </span>
                        <ul v-if="one.applications.length" class="flex flex-wrap gap-1">
                            <li v-for="applied in one.applications" :key="applied.id">
                                <Badge as-child variant="outline">
                                    <Link :href="pipelineRoutes.application(applied.id)">
                                        {{ applied.number }} · {{ applied.stage }} ·
                                        {{ applicationStatusLabels[applied.status] }}
                                    </Link>
                                </Badge>
                            </li>
                        </ul>
                        <span v-else class="text-sm text-muted-foreground">Belum pernah dilamarkan.</span>
                        <span v-if="blocked(one)" class="text-sm text-muted-foreground">{{ blocked(one) }}</span>
                    </div>
                    <Button v-if="!blocked(one)" variant="outline" size="sm" class="w-fit" @click="applying = one.id">
                        <PlusIcon aria-hidden="true" />
                        Lamarkan
                    </Button>
                </li>
            </ul>
        </CardContent>
    </Card>

    <footer v-if="candidates.total" class="mt-4 flex flex-wrap items-center justify-between gap-3 px-1">
        <p class="text-sm text-muted-foreground">
            Menampilkan {{ formatNumber(candidates.from ?? 0) }}–{{ formatNumber(candidates.to ?? 0) }} dari
            {{ formatNumber(candidates.total) }} kandidat
        </p>
        <nav v-if="candidates.last_page > 1" aria-label="Halaman talent pool" class="flex gap-2">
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

    <ApplyDialog
        :tenant="tenant"
        :candidate="chosen ? { id: chosen.id, name: chosen.full_name } : null"
        :openings="available"
        @close="applying = null"
    />
</template>
