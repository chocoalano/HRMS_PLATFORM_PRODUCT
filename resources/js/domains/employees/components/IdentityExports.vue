<script setup lang="ts">
import { router, useForm, usePage } from '@inertiajs/vue3';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDateTime } from '@/shared/lib/format';
import { employeeRoutes } from '../api/routes';
import { statusLabels } from '../schemas/labels';
import type { IdentityExportRequest, IdentityExports } from '../types';

const props = defineProps<{ tenant: string; exports: IdentityExports }>();

const page = usePage();
const refused = computed(() => (page.props.errors as Record<string, string | undefined>).decision);

const form = useForm({ tenant: props.tenant, purpose: '', format: 'xlsx', status: '' });

const statuses = [
    { value: '', label: 'Semua status' },
    ...Object.entries(statusLabels).map(([value, label]) => ({ value, label })),
];
const formats = [
    { value: 'xlsx', label: 'Excel (.xlsx)' },
    { value: 'csv', label: 'CSV' },
];
const states: Record<IdentityExportRequest['state'], string> = {
    pending: 'Menunggu persetujuan',
    approved: 'Disetujui',
    rejected: 'Ditolak',
    expired: 'Kedaluwarsa',
};

function ask() {
    form.post(employeeRoutes.identityExports, { preserveScroll: true, onSuccess: () => (form.purpose = '') });
}

function decide(request: number, approve: boolean) {
    router.put(employeeRoutes.identityExport(request), { tenant: props.tenant, approve }, { preserveScroll: true });
}
</script>

<template>
    <div class="flex flex-col gap-4">
        <Notice v-if="!exports.other_approvers" tone="warning">
            <template #title>Belum ada orang lain yang bisa menyetujui</template>
            Minta pengatur izin memberi izin data sensitif dan export kepada satu orang lagi.
        </Notice>

        <form class="flex flex-col gap-4" @submit.prevent="ask">
            <div class="flex flex-col gap-2">
                <Label for="purpose">Keperluan</Label>
                <Textarea
                    id="purpose"
                    v-model="form.purpose"
                    rows="2"
                    required
                    minlength="10"
                    maxlength="200"
                    :aria-invalid="form.errors.purpose ? true : undefined"
                    aria-describedby="purpose-hint"
                />
                <p id="purpose-hint" class="text-sm text-muted-foreground">
                    Dibaca oleh penyetuju, dicatat di jejak audit, dan tertulis di baris pertama berkas.
                </p>
                <p v-if="form.errors.purpose" class="text-sm text-destructive">{{ form.errors.purpose }}</p>
            </div>
            <div class="flex flex-wrap items-end gap-4">
                <div class="flex flex-col gap-2">
                    <Label for="identity_status">Karyawan</Label>
                    <OptionSelect id="identity_status" v-model="form.status" class="w-44" :options="statuses" />
                </div>
                <div class="flex flex-col gap-2">
                    <Label for="identity_format">Format</Label>
                    <OptionSelect id="identity_format" v-model="form.format" class="w-44" :options="formats" />
                </div>
                <Button type="submit" :disabled="form.processing">Ajukan export</Button>
            </div>
        </form>

        <p v-if="refused" role="alert" class="text-sm text-destructive">{{ refused }}</p>

        <ul v-if="exports.requests.length" class="flex flex-col divide-y border-t">
            <li v-for="request in exports.requests" :key="request.id" class="flex flex-col gap-2 py-3">
                <div class="flex flex-wrap items-center justify-between gap-2">
                    <p class="text-sm font-medium">{{ request.mine ? 'Permintaan Anda' : request.requested_by }}</p>
                    <Badge :variant="request.state === 'approved' ? 'default' : 'secondary'">
                        {{ states[request.state] }}
                    </Badge>
                </div>
                <p class="text-sm break-words">{{ request.purpose }}</p>
                <p class="text-xs text-muted-foreground">
                    {{ formatDateTime(request.created_at) }} · {{ request.format.toUpperCase() }} ·
                    {{ request.status ? statusLabels[request.status] : 'Semua status' }}
                    <template v-if="request.decided_by"> · diputuskan {{ request.decided_by }}</template>
                    <template v-if="request.state === 'approved' && request.expires_at">
                        · berlaku sampai {{ formatDateTime(request.expires_at) }}
                    </template>
                </p>
                <div v-if="request.state === 'pending' && !request.mine" class="flex gap-2">
                    <Button size="sm" @click="decide(request.id, true)">Setujui</Button>
                    <Button size="sm" variant="outline" @click="decide(request.id, false)">Tolak</Button>
                </div>
                <Button v-if="request.state === 'approved' && request.mine" as-child size="sm" class="self-start">
                    <a :href="employeeRoutes.identityExportFile(request.id)">Unduh berkas</a>
                </Button>
            </li>
        </ul>
    </div>
</template>
