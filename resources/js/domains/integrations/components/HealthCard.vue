<script setup lang="ts">
import { computed } from 'vue';

import { Badge } from '@/shared/components/ui/badge';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { formatDateTime, formatNumber } from '@/shared/lib/format';
import { durationText, healthLabels, healthTones, knownLabels } from '../schemas/labels';
import type { HealthConnection } from '../types';
import { useAppName } from '@/shared/composables/useAppName';

const { appName } = useAppName();

/**
 * One connection and how it is doing. A thing nobody set up is said not to be configured, never healthy,
 * and the platform's own sign-in is not judged, since HRMS sees none of it.
 */
const props = defineProps<{ connection: HealthConnection }>();

const judged = computed(() => ['healthy', 'degraded', 'failed'].includes(props.connection.status));
const machines = computed(() => props.connection.kind === 'machines');
</script>

<template>
    <Card>
        <CardHeader>
            <div class="flex flex-wrap items-center gap-2">
                <h3 class="text-base font-medium">{{ connection.name }}</h3>
                <Badge :variant="healthTones[connection.status]">{{ healthLabels[connection.status] }}</Badge>
            </div>
            <CardDescription v-if="connection.status === 'not_configured'">
                Belum ada yang diatur untuk sambungan ini, jadi tidak ada yang bisa dinilai sehat atau tidak.
            </CardDescription>
            <CardDescription v-else-if="connection.status === 'managed'">
                Dijalankan platform. {{ appName }} tidak menilai kesehatannya; hanya yang diketahuinya yang ditampilkan.
            </CardDescription>
        </CardHeader>
        <CardContent v-if="judged || connection.known.length" class="flex flex-col gap-1 text-sm">
            <template v-if="judged">
                <p v-if="connection.oldest_waiting_seconds !== null">
                    Menunggu paling lama {{ durationText(connection.oldest_waiting_seconds) }}
                </p>
                <p v-else class="text-muted-foreground">Tidak ada yang menunggu.</p>
                <p v-if="machines && connection.freshness_seconds !== null">
                    Mesin yang terdiam paling lama: {{ durationText(connection.freshness_seconds) }}
                </p>
                <p v-if="connection.tried > 0">
                    {{ formatNumber(connection.errors) }} dari {{ formatNumber(connection.tried) }} percobaan gagal
                    <template v-if="connection.error_percent !== null">({{ connection.error_percent }}%)</template>
                    dalam 24 jam
                </p>
                <p v-if="connection.latency">
                    Latensi p50 {{ connection.latency.p50_ms }} ms · p95 {{ connection.latency.p95_ms }} ms
                </p>
                <p v-if="connection.last_success_at" class="text-muted-foreground">
                    Terakhir berhasil {{ formatDateTime(connection.last_success_at) }}
                </p>
            </template>
            <dl v-if="connection.known.length" class="flex flex-col gap-1">
                <div v-for="known in connection.known" :key="known.label" class="flex justify-between gap-4">
                    <dt>{{ knownLabels[known.label] ?? known.label }}</dt>
                    <dd class="tabular-nums">{{ formatNumber(known.count) }}</dd>
                </div>
            </dl>
        </CardContent>
    </Card>
</template>
