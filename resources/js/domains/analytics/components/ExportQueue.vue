<script setup lang="ts">
import { CheckIcon, ShieldOffIcon, XIcon } from '@lucide/vue';
import { computed } from 'vue';

import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { formatDateTime } from '@/shared/lib/format';
import { useExportDecision } from '../composables/useExports';
import { formatLabels } from '../schemas/labels';
import type { Awaiting } from '../types';
import ClassificationBadge from './ClassificationBadge.vue';
import LoadingRows from './LoadingRows.vue';

const props = defineProps<{
    tenant: string;
    /** Requests that wait for the person to agree, or grants that can still be taken and may be taken back. */
    kind: 'waiting' | 'standing';
    /** Not there until the server has read them. */
    items?: Awaiting[];
}>();

const { deciding, decide } = useExportDecision(props.tenant);

const words = computed(() =>
    props.kind === 'waiting'
        ? {
              title: 'Menunggu persetujuan Anda',
              description: 'Berkas laporan yang meminta persetujuan orang lain. Isi berkasnya tidak tampil di sini.',
              loading: 'Memuat permintaan',
              none: 'Tidak ada permintaan yang menunggu Anda.',
              when: 'diajukan',
          }
        : {
              title: 'Izin unduh yang masih berlaku',
              description:
                  'Izin yang sudah disetujui, belum dipakai, dan belum lewat waktunya. Mencabutnya membuat berkasnya tidak bisa diunduh.',
              loading: 'Memuat izin unduh',
              none: 'Tidak ada izin unduh yang masih berlaku.',
              when: 'diajukan',
          },
);
</script>

<template>
    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">{{ words.title }}</h2>
            <CardDescription>{{ words.description }}</CardDescription>
        </CardHeader>
        <CardContent>
            <LoadingRows v-if="items === undefined" :rows="2" :label="words.loading" />
            <p v-else-if="items.length === 0" class="text-sm text-muted-foreground">{{ words.none }}</p>
            <ul v-else class="flex flex-col gap-3">
                <li
                    v-for="one in items"
                    :key="one.id"
                    class="flex flex-col gap-2 rounded-lg border p-3 sm:flex-row sm:items-center"
                >
                    <div class="flex min-w-0 flex-1 flex-col gap-1 text-sm">
                        <span class="font-medium">
                            {{ one.asker ?? 'Akun yang sudah dihapus' }}
                            <ClassificationBadge :value="one.class" class="ml-1" />
                        </span>
                        <span>{{ one.purpose }}</span>
                        <span class="text-xs text-muted-foreground">
                            {{ formatLabels[one.format] }} · {{ words.when }} {{ formatDateTime(one.created_at) }}
                        </span>
                    </div>
                    <div v-if="kind === 'waiting'" class="flex gap-2">
                        <Button :disabled="deciding === one.id" @click="decide(one.run_id, one.id, 'approve')">
                            <CheckIcon aria-hidden="true" />
                            Setujui
                        </Button>
                        <Button
                            variant="outline"
                            :disabled="deciding === one.id"
                            @click="decide(one.run_id, one.id, 'reject')"
                        >
                            <XIcon aria-hidden="true" />
                            Tolak
                        </Button>
                    </div>
                    <div v-else class="flex gap-2">
                        <Button
                            variant="outline"
                            :disabled="deciding === one.id"
                            @click="decide(one.run_id, one.id, 'revoke')"
                        >
                            <ShieldOffIcon aria-hidden="true" />
                            Cabut
                        </Button>
                    </div>
                </li>
            </ul>
        </CardContent>
    </Card>
</template>
