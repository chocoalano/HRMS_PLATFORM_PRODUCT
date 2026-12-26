<script setup lang="ts">
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import type { SlaTarget } from '../types';
import SlaTargetRow from './SlaTargetRow.vue';

/**
 * What the client agreed to for each severity. There is no default: until a target is set, no clock is
 * shown for it and none can be overrun.
 */
const props = defineProps<{ tenant: string; targets: SlaTarget[] }>();

const agreed = computed(() =>
    props.targets.some((target) => target.respond_minutes !== null || target.restore_minutes !== null),
);
</script>

<template>
    <Card data-tour="sla">
        <CardHeader>
            <h2 class="text-base font-medium">Target SLA</h2>
            <CardDescription>
                Menit sampai respons pertama dan sampai pulih, per tingkat. Tidak ada nilai bawaan: isi hanya yang sudah
                disepakati dengan klien. Melewati target membunyikan bel bagi pengelola integrasi.
            </CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-4">
            <Notice v-if="!agreed" tone="info">
                Target SLA belum disepakati. Selama kosong, insiden tidak menampilkan jam SLA.
            </Notice>
            <SlaTargetRow v-for="target in targets" :key="target.severity" :tenant="tenant" :target="target" />
        </CardContent>
    </Card>
</template>
