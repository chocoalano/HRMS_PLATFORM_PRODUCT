<script setup lang="ts">
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardHeader } from '@/shared/components/ui/card';
import { Spinner } from '@/shared/components/ui/spinner';
import type { KeptPunch } from '../composables/punchStore';

defineProps<{ waiting: KeptPunch[]; sending: boolean }>();
defineEmits<{ send: []; discard: [key: string] }>();

const made = new Intl.DateTimeFormat('id-ID', { dateStyle: 'medium', timeStyle: 'short' });
</script>

<template>
    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">Tersimpan di perangkat ({{ waiting.length }})</h2>
            <p class="text-sm text-muted-foreground">
                Dikirim sendiri saat tersambung, paling lama 72 jam sejak dibuat. Selalu ditinjau atasan atau HR.
            </p>
        </CardHeader>
        <CardContent class="flex flex-col gap-3">
            <ul class="divide-y">
                <li
                    v-for="one in waiting"
                    :key="one.key"
                    class="flex flex-wrap items-center justify-between gap-2 py-3"
                >
                    <div class="min-w-0">
                        <p class="font-medium">
                            {{ one.direction === 'in' ? 'Masuk' : 'Pulang' }},
                            {{ made.format(new Date(one.device_at)) }}
                        </p>
                        <p v-if="one.error" class="text-sm break-words text-destructive">{{ one.error }}</p>
                    </div>
                    <div class="flex items-center gap-2">
                        <Badge :variant="one.error ? 'destructive' : 'outline'">
                            {{ one.error ? 'Ditolak' : 'Menunggu' }}
                        </Badge>
                        <Button size="sm" variant="ghost" :disabled="sending" @click="$emit('discard', one.key)">
                            Hapus
                        </Button>
                    </div>
                </li>
            </ul>
            <Button size="sm" variant="outline" class="self-start" :disabled="sending" @click="$emit('send')">
                <Spinner v-if="sending" />
                Kirim sekarang
            </Button>
        </CardContent>
    </Card>
</template>
