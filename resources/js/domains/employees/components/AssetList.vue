<script setup lang="ts">
import { Badge } from '@/shared/components/ui/badge';
import { formatDate } from '@/shared/lib/format';
import { assetKindLabels } from '../schemas/labels';
import type { Asset } from '../types';

defineProps<{ assets: Asset[] }>();
</script>

<template>
    <ul v-if="assets.length" class="flex flex-col divide-y">
        <li v-for="asset in assets" :key="asset.id" class="flex flex-col gap-2 py-3 first:pt-0">
            <div class="flex flex-wrap items-center justify-between gap-2">
                <p class="text-sm font-medium break-words">{{ asset.name }}</p>
                <Badge variant="secondary">{{ asset.returned_on ? 'Sudah kembali' : 'Dipegang' }}</Badge>
            </div>
            <p class="text-sm text-muted-foreground">
                {{ assetKindLabels[asset.kind] }}
                <template v-if="asset.code">· Kode {{ asset.code }}</template>
                <template v-if="asset.serial">· Nomor seri {{ asset.serial }}</template>
            </p>
            <p class="text-sm">
                Diserahkan {{ formatDate(asset.handed_over_on) }}
                <template v-if="asset.condition">· {{ asset.condition }}</template>
            </p>
            <p v-if="asset.returned_on" class="text-sm">
                Dikembalikan {{ formatDate(asset.returned_on) }}
                <template v-if="asset.return_condition">· {{ asset.return_condition }}</template>
            </p>
            <slot name="actions" :asset="asset" />
        </li>
    </ul>
    <p v-else class="text-sm text-muted-foreground">Belum ada aset yang diserahkan.</p>
</template>
