<script setup lang="ts">
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDay, formatNumber } from '@/shared/lib/format';
import type { LeaveReport } from '../types';

defineProps<{ report: LeaveReport }>();
</script>

<template>
    <div class="grid items-start gap-4 lg:grid-cols-2">
        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Menunggu persetujuan</h2>
                <CardDescription>Yang paling lama menunggu di atas.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!report.waiting.length" class="text-sm text-muted-foreground">
                    Tidak ada pengajuan yang menunggu.
                </p>
                <ul v-else class="divide-y">
                    <li
                        v-for="(one, index) in report.waiting"
                        :key="index"
                        class="flex flex-wrap items-center justify-between gap-2 py-3 first:pt-0"
                    >
                        <div class="min-w-0">
                            <p class="text-sm font-medium break-words">{{ one.name }}</p>
                            <p class="text-sm text-muted-foreground">
                                {{ one.type }} mulai {{ formatDay(one.starts_on) }}
                            </p>
                        </div>
                        <p class="text-sm">Menunggu {{ one.waited_days }} hari</p>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Cuti terpakai per jenis</h2>
                <CardDescription>Yang sudah disetujui dan mulai tahun {{ report.year }}.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!report.used.length" class="text-sm text-muted-foreground">
                    Belum ada cuti disetujui tahun {{ report.year }}.
                </p>
                <ul v-else class="divide-y">
                    <li
                        v-for="one in report.used"
                        :key="one.type"
                        class="flex flex-wrap items-center justify-between gap-2 py-3 first:pt-0"
                    >
                        <p class="text-sm font-medium">{{ one.type }}</p>
                        <p class="text-sm">
                            {{ formatNumber(one.days) }} hari
                            <span class="text-muted-foreground">({{ one.requests }} pengajuan)</span>
                        </p>
                    </li>
                </ul>
            </CardContent>
        </Card>

        <Card class="lg:col-span-2">
            <CardHeader>
                <h2 class="text-base font-medium">Saldo dan cuti hangus</h2>
                <CardDescription>Karyawan yang masih bekerja. Hangus dihitung sejak saldo dicatat.</CardDescription>
            </CardHeader>
            <CardContent>
                <p v-if="!report.balances.length" class="text-sm text-muted-foreground">Belum ada saldo.</p>
                <Table v-else>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Karyawan</TableHead>
                            <TableHead>Jenis cuti</TableHead>
                            <TableHead>Saldo</TableHead>
                            <TableHead>Hangus</TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        <TableRow v-for="(one, index) in report.balances" :key="index">
                            <TableCell class="font-medium">{{ one.name }}</TableCell>
                            <TableCell>{{ one.type }}</TableCell>
                            <TableCell class="tabular-nums">{{ formatNumber(one.balance) }}</TableCell>
                            <TableCell class="tabular-nums">{{ formatNumber(one.expired) }}</TableCell>
                        </TableRow>
                    </TableBody>
                </Table>
            </CardContent>
        </Card>
    </div>
</template>
