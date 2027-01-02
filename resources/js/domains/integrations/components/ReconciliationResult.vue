<script setup lang="ts">
import { RotateCwIcon } from '@lucide/vue';
import { computed } from 'vue';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDateTime, formatNumber } from '@/shared/lib/format';
import { useRedelivery } from '../composables/useReconciliation';
import { groupsOf } from '../schemas/reconciliation';
import type { ReconciliationDetail } from '../types';
import { useAppName } from '@/shared/composables/useAppName';

const { appName } = useAppName();

/** What one reconciliation found. An unknown id is reported and never changed: HRMS has no such event. */
const props = defineProps<{ tenant: string; run: ReconciliationDetail }>();

const { form, send } = useRedelivery(props.tenant);
const groups = computed(() => groupsOf(props.run));
const list = computed(() => props.run.kind === 'list');

const titles = {
    missing: 'Kurang di penerima',
    unknown: `Tak dikenal di ${appName.value}`,
    matched: 'Cocok di kedua pihak',
};
const hints = {
    missing: `${appName.value} sudah mengirim event ini, tetapi tidak ada di daftar penerima. Dapat dikirim ulang.`,
    unknown: `Ada di daftar penerima, tetapi ${appName.value} tidak punya event itu untuk langganan ini pada jendela ini. Ia dilaporkan saja dan tidak diubah.`,
    matched: 'Ada di kedua pihak.',
};

function ids(key: 'missing' | 'unknown'): { shown: string[]; total: number } {
    return key === 'missing'
        ? { shown: props.run.missing_ids, total: props.run.missing_total }
        : { shown: props.run.unknown_ids, total: props.run.unknown_total };
}
</script>

<template>
    <Card data-tour="hasil">
        <CardHeader>
            <h2 class="text-base font-medium">
                {{
                    list ? `Hasil daftar penerima (${run.subscription ?? 'langganan dihapus'})` : 'Pemeriksaan internal'
                }}
            </h2>
            <CardDescription>
                {{ formatDateTime(run.window_from) }} sampai {{ formatDateTime(run.window_to) }} · dijalankan
                {{ formatDateTime(run.created_at) }}
            </CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4 text-sm">
            <template v-if="list">
                <p>
                    {{ appName }} seharusnya mengirim {{ formatNumber(run.published) }} event pada jendela ini; daftar
                    penerima memuat {{ formatNumber(run.received ?? 0) }} baris.
                </p>
                <div v-for="group in groups" :key="group.key" class="flex flex-col gap-2 rounded-md border p-3">
                    <div class="flex flex-wrap items-center gap-2">
                        <h3 class="font-medium">{{ titles[group.key] }}</h3>
                        <Badge :variant="group.key === 'matched' ? 'default' : group.count ? 'destructive' : 'outline'"
                            >{{ formatNumber(group.count) }} ID event</Badge
                        >
                    </div>
                    <p class="text-muted-foreground">{{ hints[group.key] }}</p>
                    <p v-if="group.note" class="text-muted-foreground">{{ group.note }}</p>
                    <template v-if="group.key !== 'matched' && ids(group.key).shown.length">
                        <ul class="flex max-h-48 flex-col gap-1 overflow-y-auto font-mono text-xs break-all">
                            <li v-for="id in ids(group.key).shown" :key="id">{{ id }}</li>
                        </ul>
                        <p
                            v-if="ids(group.key).total > ids(group.key).shown.length"
                            class="text-xs text-muted-foreground"
                        >
                            Menampilkan {{ ids(group.key).shown.length }} dari {{ formatNumber(ids(group.key).total) }}.
                        </p>
                    </template>
                </div>
                <div v-if="run.can_redeliver" class="flex flex-col gap-2">
                    <Button
                        class="w-fit"
                        :disabled="form.processing"
                        :aria-busy="form.processing"
                        @click="send(run.id)"
                    >
                        <Spinner v-if="form.processing" />
                        <RotateCwIcon v-else aria-hidden="true" />
                        Kirim ulang yang kurang
                    </Button>
                    <p class="text-muted-foreground">
                        Sekali untuk satu pemeriksaan. Isi dan ID event tidak berubah, jadi penerima dapat menyaring
                        ganda lewat <code class="font-mono text-xs">idempotency-key</code>. Pengiriman berjalan lewat
                        antrean, bukan seketika.
                    </p>
                </div>
                <p v-else-if="run.redelivered_at" class="rounded-md border bg-muted/40 p-3">
                    Sudah dikirim ulang {{ formatDateTime(run.redelivered_at) }}: {{ run.redelivered }} pengiriman
                    dibuat atau dijadwalkan lagi.
                </p>
            </template>
            <template v-else>
                <p>
                    Ditemukan {{ formatNumber(run.orphans) }} pengiriman yang belum pernah dibuat, dan
                    {{ formatNumber(run.recreated) }} dibuat sekarang. Dari {{ formatNumber(run.published) }} pasangan
                    event dan langganan, {{ formatNumber(run.matched) }} sudah punya pengiriman.
                </p>
            </template>
        </CardContent>
    </Card>
</template>
