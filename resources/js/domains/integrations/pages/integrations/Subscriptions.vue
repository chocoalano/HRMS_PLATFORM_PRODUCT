<script setup lang="ts">
import { usePage } from '@inertiajs/vue3';
import { PlusIcon, WebhookIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { useWorkspace } from '@/shared/composables/useWorkspace';
import LoadingRows from '../../components/LoadingRows.vue';
import SubscriptionCard from '../../components/SubscriptionCard.vue';
import SubscriptionForm from '../../components/SubscriptionForm.vue';
import type { CatalogEvent, SecretRules, Subscription } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { appName } = useAppName();

const props = defineProps<{
    tenant: string;
    events: CatalogEvent[];
    rules: SecretRules;
    local_allowed: boolean;
    /** Not there until the server has read it. */
    subscriptions?: Subscription[];
}>();

const workspace = useWorkspace();
const page = usePage();
const allowed = computed(() => workspace.can('integrations.manage'));
const problems = computed(() => (page.props.errors ?? {}) as Record<string, string | undefined>);
const creating = ref(false);

const guide = {
    id: 'integrations-subscriptions',
    tour: [
        {
            target: 'buat',
            title: 'Buat langganan',
            text: 'Daftarkan penerima baru: alamatnya, event yang diminta, dan rahasia penandatangan.',
        },
        {
            target: 'langganan',
            title: 'Penerima terdaftar',
            text: 'Tiap penerima dikirimi eventnya sendiri-sendiri; satu yang mati tidak menahan yang lain.',
        },
        {
            target: 'aturan',
            title: 'Aturan rahasia',
            text: 'Rahasia tersimpan terenkripsi, atau dibaca dari variabel lingkungan berawalan khusus organisasi ini.',
        },
    ],
    steps: [
        'Pilih Buat langganan, isi nama dan alamat https penerima, lalu pilih event yang diminta.',
        'Pilih domain atau event tertentu bila bisa. Semua event mengirim juga data pribadi dan keuangan, jadi harus disetujui tersurat. Event berlabel Usang hanya terkirim bila namanya disebut; ganti ke versi barunya.',
        'Isi rahasia penandatangan, atau nama variabel lingkungan berawalan khusus organisasi ini (ditampilkan di kolom isian). Langganan lama yang bertanda Perlu diganti harus diputar rahasianya. Bagikan rahasia yang sama kepada penerima.',
        'Penerima hanya menerima event yang terjadi sesudah langganan dibuat. Matikan langganan untuk menahan pengiriman tanpa menghapusnya.',
        'Putar rahasia bila bocor atau berganti orang; rahasia lama tetap ikut menandatangani 24 jam supaya penerima sempat berganti.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Langganan webhook"
        :description="`Penerima event ${appName} milik perusahaan ini, dan rahasia yang menandatangani kiriman ke mereka.`"
    >
        <template #actions>
            <Button data-tour="buat" :disabled="!allowed" @click="creating = true">
                <PlusIcon aria-hidden="true" />
                Buat langganan
            </Button>
        </template>
    </PageHeader>

    <Notice v-if="!allowed" tone="warning">Anda tidak punya izin mengelola integrasi di organisasi ini.</Notice>
    <div v-else class="flex flex-col gap-6">
        <Notice v-if="problems.subscription" tone="danger">{{ problems.subscription }}</Notice>

        <div data-tour="langganan" class="flex flex-col gap-4">
            <LoadingRows v-if="subscriptions === undefined" label="Memuat langganan" />
            <Empty v-else-if="subscriptions.length === 0">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><WebhookIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada langganan</EmptyTitle>
                    <EmptyDescription>
                        Tanpa langganan, event hanya sampai ke webhook platform. Buat langganan untuk mengirimnya ke
                        sistem lain.
                    </EmptyDescription>
                </EmptyHeader>
            </Empty>
            <SubscriptionCard
                v-for="subscription in subscriptions ?? []"
                :key="subscription.id"
                :tenant="tenant"
                :subscription="subscription"
                :events="events"
                :rules="rules"
                :local-allowed="local_allowed"
            />
        </div>

        <Card data-tour="aturan">
            <CardHeader>
                <h2 class="text-base font-medium">Aturan rahasia dan pengiriman</h2>
                <CardDescription>Berlaku untuk semua langganan.</CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-2 text-sm">
                <p>
                    Rahasia yang diketik disimpan terenkripsi, paling sedikit {{ rules.min_length }} karakter, dan
                    rahasia yang sudah disimpan tidak ditampilkan lagi.
                </p>
                <p>
                    Rahasia dari variabel lingkungan ditulis <code class="font-mono text-xs">env:NAMA</code>; nama
                    variabel harus berawalan <code class="font-mono text-xs">{{ rules.env_prefix }}</code> dan sudah
                    diisi di server. Awalan itu khusus organisasi ini: variabel organisasi lain dan nama lain, seperti
                    kunci aplikasi, ditolak saat disimpan maupun saat mengirim.
                </p>
                <p>
                    Paling banyak {{ rules.max_subscriptions }} langganan, tiap langganan paling banyak
                    {{ rules.max_patterns }} pola. Pengiriman diulang 1, 5, 30, 120, dan 720 menit; gagal enam kali
                    masuk Antrean gagal.
                </p>
            </CardContent>
        </Card>
    </div>

    <SubscriptionForm
        v-if="creating"
        v-model:open="creating"
        :tenant="tenant"
        :events="events"
        :rules="rules"
        :local-allowed="local_allowed"
        :subscription="null"
    />
</template>
