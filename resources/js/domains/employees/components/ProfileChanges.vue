<script setup lang="ts">
import { useForm, usePage } from '@inertiajs/vue3';
import { computed, ref } from 'vue';

import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { formatDateTime } from '@/shared/lib/format';
import { employeeRoutes } from '../api/routes';
import { identityLabels, profileFieldLabels, profileStateLabels, profileValue } from '../schemas/labels';
import type { Identity, OwnChange } from '../types';
import ProfileChangeForm from './ProfileChangeForm.vue';

const props = defineProps<{
    tenant: string;
    /** The numbers, masked. `null` while nothing has been recorded. */
    identity: Identity | null;
    can_update: boolean;
    /** What the person asked before, newest first. */
    changes: OwnChange[];
}>();

const rows = computed(() =>
    Object.entries(identityLabels).map(([field, label]) => ({
        label,
        value: props.identity?.[field as keyof Identity] ?? null,
    })),
);
const pending = computed(() => props.changes.find((change) => change.status === 'pending'));

const page = usePage();
const failed = computed(() => (page.props.errors as Record<string, string> | undefined)?.change);

// Stays open while the server has something to say about what was sent.
const asking = ref(Object.keys(page.props.errors ?? {}).length > 0);

const cancelling = ref(false);
const cancel = useForm({ tenant: props.tenant });

function takeBack(change: OwnChange) {
    cancel.delete(employeeRoutes.ownProfileChange(change.id), {
        preserveScroll: true,
        onFinish: () => (cancelling.value = false),
    });
}
</script>

<template>
    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">Data pribadi dan rekening</h2>
            <CardDescription>Nomor ditampilkan sebagian. Perubahannya diperiksa HR lebih dulu.</CardDescription>
        </CardHeader>
        <CardContent class="flex flex-col gap-5">
            <dl class="grid gap-x-8 gap-y-4 sm:grid-cols-2">
                <div v-for="row in rows" :key="row.label" class="flex flex-col gap-1">
                    <dt class="text-sm text-muted-foreground">{{ row.label }}</dt>
                    <dd class="break-words">
                        <template v-if="row.value">{{ row.value }}</template>
                        <span v-else class="text-muted-foreground">Belum diisi</span>
                    </dd>
                </div>
            </dl>

            <template v-if="can_update">
                <Notice v-if="pending" tone="info" title="Satu pengajuan sedang menunggu HR">
                    Pengajuan berikutnya bisa dibuat setelah yang ini diputuskan atau dibatalkan.
                </Notice>
                <template v-else>
                    <ProfileChangeForm v-if="asking" :tenant="tenant" />
                    <Button type="button" variant="outline" class="w-fit" @click="asking = !asking">
                        {{ asking ? 'Tutup formulir' : 'Ajukan perubahan' }}
                    </Button>
                </template>
            </template>

            <div v-if="changes.length" class="flex flex-col gap-2 border-t pt-4">
                <h3 class="text-sm font-medium">Riwayat pengajuan</h3>
                <Notice v-if="failed && pending" tone="danger">{{ failed }}</Notice>
                <ul class="flex flex-col divide-y">
                    <li v-for="change in changes" :key="change.id" class="flex flex-col gap-2 py-3">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <p class="text-sm text-muted-foreground">
                                Diajukan {{ formatDateTime(change.created_at) }}
                            </p>
                            <Badge :variant="change.status === 'rejected' ? 'destructive' : 'secondary'">
                                {{ profileStateLabels[change.status] }}
                            </Badge>
                        </div>
                        <ul class="text-sm">
                            <li v-for="entry in change.values" :key="entry.field" class="break-words">
                                {{ profileFieldLabels[entry.field] }}: {{ profileValue(entry.field, entry.value) }}
                            </li>
                        </ul>
                        <p v-if="change.note" class="text-sm">Alasan: {{ change.note }}</p>
                        <ConfirmDialog
                            v-if="change.status === 'pending' && can_update"
                            v-model:open="cancelling"
                            title="Batalkan pengajuan ini?"
                            description="Data Anda tetap seperti sekarang dan bukti yang diunggah dihapus."
                            confirm-label="Batalkan pengajuan"
                            destructive
                            :processing="cancel.processing"
                            @confirm="takeBack(change)"
                        >
                            <template #trigger>
                                <Button type="button" variant="outline" size="sm" class="w-fit">
                                    Batalkan pengajuan
                                </Button>
                            </template>
                        </ConfirmDialog>
                    </li>
                </ul>
            </div>
        </CardContent>
    </Card>
</template>
