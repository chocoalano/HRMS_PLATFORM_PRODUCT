<script setup lang="ts">
import { CalendarDaysIcon } from '@lucide/vue';
import { computed } from 'vue';

import { stateLabels } from '@/domains/approvals';
import ConfirmDialog from '@/shared/components/feedback/ConfirmDialog.vue';
import Notice from '@/shared/components/feedback/Notice.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { useLeaveRequest } from '../composables/useLeaveRequest';
import { dayCount, spokenWhen } from '../schemas/labels';
import type { BookRequest } from '../types';

const props = defineProps<{ tenant: string; requests: BookRequest[] }>();

const { removal, cancelling, cancel } = useLeaveRequest(props.tenant);
const refused = computed(() => (removal.errors as Record<string, string | undefined>).request);
</script>

<template>
    <Notice v-if="refused" tone="danger" class="mb-6">{{ refused }}</Notice>

    <Card>
        <CardHeader>
            <h2 class="text-base font-medium">Pengajuan cuti</h2>
            <CardDescription>Dari 90 hari ke belakang sampai setahun ke depan.</CardDescription>
        </CardHeader>
        <CardContent>
            <Empty v-if="!requests.length">
                <EmptyHeader>
                    <EmptyMedia variant="icon"><CalendarDaysIcon /></EmptyMedia>
                    <EmptyTitle>Belum ada pengajuan</EmptyTitle>
                    <EmptyDescription>Pengajuan cuti karyawan tampil di sini.</EmptyDescription>
                </EmptyHeader>
            </Empty>
            <Table v-else>
                <TableHeader>
                    <TableRow>
                        <TableHead>Karyawan</TableHead>
                        <TableHead>Jenis</TableHead>
                        <TableHead>Tanggal</TableHead>
                        <TableHead class="text-right">Hari</TableHead>
                        <TableHead>Status</TableHead>
                        <TableHead><span class="sr-only">Tindakan</span></TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="one in requests" :key="one.id">
                        <TableCell>{{ one.who }}</TableCell>
                        <TableCell>{{ one.type_name }}</TableCell>
                        <TableCell>{{ spokenWhen(one) }}</TableCell>
                        <TableCell class="text-right tabular-nums">{{ dayCount(one.days) }}</TableCell>
                        <TableCell>
                            <Badge :variant="one.status === 'approved' ? 'default' : 'outline'">
                                {{ stateLabels[one.status] }}
                            </Badge>
                        </TableCell>
                        <TableCell class="text-right">
                            <ConfirmDialog
                                v-if="one.status === 'approved'"
                                :open="cancelling === one.id"
                                title="Batalkan cuti yang sudah disetujui?"
                                :description="`Saldo ${one.who} dikembalikan ${dayCount(one.days)} hari.`"
                                confirm-label="Batalkan cuti"
                                :processing="removal.processing"
                                destructive
                                @update:open="cancelling = $event ? one.id : null"
                                @confirm="cancel(one.id)"
                            >
                                <template #trigger>
                                    <Button size="sm" variant="outline">Batalkan</Button>
                                </template>
                            </ConfirmDialog>
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </CardContent>
    </Card>
</template>
