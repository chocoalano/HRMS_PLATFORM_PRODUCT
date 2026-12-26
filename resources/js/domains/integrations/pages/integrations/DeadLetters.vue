<script setup lang="ts">
import { Link, router, usePage } from '@inertiajs/vue3';
import { InboxIcon } from '@lucide/vue';
import { computed, ref, watch } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Tabs, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { Textarea } from '@/shared/components/ui/textarea';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import { integrationsRoutes } from '../../api/routes';
import DeadLetterTable from '../../components/DeadLetterTable.vue';
import LoadingRows from '../../components/LoadingRows.vue';
import { useDeadLetterActions } from '../../composables/useDeadLetters';
import { sourceHints, sourceLabels } from '../../schemas/labels';
import type { DeadLetter, DeadLetterSource } from '../../types';

const props = defineProps<{
    tenant: string;
    /** The source the queue is narrowed to; empty for all. */
    source: string;
    bulk_max: number;
    reason_max: number;
    /** Not there until the server has read it. */
    letters?: DeadLetter[];
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('integrations.manage'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
const shown = ref(props.source || 'all');
const picked = ref<number[]>([]);

const {
    form,
    asking,
    reason,
    problems: asked,
    bulkProblem,
    ask,
    resend,
    discard,
    resendMany,
} = useDeadLetterActions(props.tenant);
const reasonError = computed(() => asked.value.reason ?? (form.errors as Record<string, string | undefined>).reason);
const narrowed = computed(() => (props.source in sourceLabels ? (props.source as DeadLetterSource) : null));

watch(shown, (value) => {
    picked.value = [];
    router.get(integrationsRoutes.deadLetters, value === 'all' ? {} : { source: value }, {
        preserveScroll: true,
        preserveState: true,
    });
});

const guide = {
    id: 'integrations-dead-letters',
    tour: [
        {
            target: 'sumber',
            title: 'Sumber',
            text: 'Lima antrean digabung di sini. Pilih satu sumber untuk menyaring, atau untuk mengirim ulang beberapa butir sekaligus.',
        },
        {
            target: 'antrean',
            title: 'Butir yang gagal',
            text: 'Dari mana asalnya, event apa, dan alasan gagalnya. Isi pesan tidak ditampilkan.',
        },
    ],
    steps: [
        'Baca alasan gagal pada tiap butir, lalu perbaiki penyebabnya dulu: penerima mati, alamat berubah, atau rahasia salah.',
        'Kirim ulang setelah penyebabnya beres. Isi dan ID event tidak berubah, jadi penerima tidak mencatat dua kali; menekan dua kali tetap satu pengiriman.',
        'Buang butir yang tidak perlu dikirim lagi. Alasan wajib diisi, butirnya hanya ditandai dan tidak dihapus.',
        'Untuk mengirim ulang banyak sekaligus, pilih satu sumber dulu; paling banyak 100 butir sekali kirim.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Antrean gagal"
        description="Pengiriman dan laporan yang gagal dari lima sumber, dalam satu daftar."
    />

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin mengelola integrasi di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.letter" tone="danger">{{ problems.letter }}</Notice>
        <Notice v-if="bulkProblem" tone="danger">{{ bulkProblem }}</Notice>
        <Notice tone="info">
            Kiriman akuntansi dan statusnya per periode juga ada di
            <Link :href="integrationsRoutes.deliveries" class="underline">Antrean kiriman akuntansi</Link>.
        </Notice>

        <div data-tour="sumber">
            <Tabs v-model="shown">
                <TabsList class="h-auto flex-wrap">
                    <TabsTrigger value="all">Semua sumber</TabsTrigger>
                    <TabsTrigger v-for="(label, key) in sourceLabels" :key="key" :value="key">{{ label }}</TabsTrigger>
                </TabsList>
            </Tabs>
            <p v-if="narrowed" class="pt-2 text-sm text-muted-foreground">{{ sourceHints[narrowed] }}</p>
        </div>

        <Card data-tour="antrean">
            <CardHeader>
                <h2 class="text-base font-medium">Butir yang menunggu</h2>
                <CardDescription>Yang gagal terakhir di atas. Paling banyak 200 butir ditampilkan.</CardDescription>
            </CardHeader>
            <CardContent>
                <LoadingRows v-if="letters === undefined" label="Memuat antrean gagal" />
                <Empty v-else-if="letters.length === 0">
                    <EmptyHeader>
                        <EmptyMedia variant="icon"><InboxIcon /></EmptyMedia>
                        <EmptyTitle>
                            {{
                                narrowed
                                    ? `Tidak ada butir gagal dari ${sourceLabels[narrowed]}`
                                    : 'Antrean gagal kosong'
                            }}
                        </EmptyTitle>
                        <EmptyDescription>
                            Yang gagal sampai atau gagal diproses muncul di sini, supaya dapat dikirim ulang atau
                            dibuang dengan alasan.
                        </EmptyDescription>
                    </EmptyHeader>
                </Empty>
                <DeadLetterTable
                    v-else
                    v-model:selected="picked"
                    :letters="letters"
                    :selectable="narrowed !== null"
                    @resend="ask('resend', $event)"
                    @discard="ask('discard', $event)"
                    @resend-selected="narrowed && resendMany(narrowed, picked, () => (picked = []))"
                />
                <p v-if="letters && letters.length && narrowed === null" class="pt-3 text-sm text-muted-foreground">
                    Pilih satu sumber di atas untuk mengirim ulang beberapa butir sekaligus.
                </p>
            </CardContent>
        </Card>
    </div>

    <ConfirmDialog
        :open="asking?.kind === 'resend'"
        title="Kirim ulang butir ini?"
        description="Isi dan ID event tetap sama, dan percobaan dihitung dari awal. Hanya butir yang masih gagal yang dikirim, jadi menekan dua kali tetap satu pengiriman."
        confirm-label="Kirim ulang"
        :processing="form.processing"
        @update:open="asking = $event ? asking : null"
        @confirm="resend"
    />
    <ConfirmDialog
        :open="asking?.kind === 'discard'"
        title="Buang butir ini dari antrean?"
        description="Butir ditandai dibuang dan tidak dikirim lagi. Ia tidak dihapus, dan alasannya tersimpan."
        confirm-label="Buang"
        destructive
        :processing="form.processing"
        @update:open="asking = $event ? asking : null"
        @confirm="discard"
    >
        <FormField
            id="discard-reason"
            v-slot="field"
            label="Alasan"
            required
            :error="reasonError"
            :hint="`Mengapa tidak perlu dikirim lagi. Paling banyak ${reason_max} karakter.`"
        >
            <Textarea
                id="discard-reason"
                v-model="reason"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>
    </ConfirmDialog>
</template>
