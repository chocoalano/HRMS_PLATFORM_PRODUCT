<script setup lang="ts">
import { Link } from '@inertiajs/vue3';
import { computed } from 'vue';

import StatusBadge from '@/components/StatusBadge.vue';
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import type { Choice, Employee, EmployeeStatus } from '@/types';

const props = defineProps<{
    employees: Employee[];
    statuses: Choice<EmployeeStatus>[];
    /** Read by screen readers only: what the rows are. */
    caption: string;
}>();

const statusLabel = computed(() => new Map(props.statuses.map((choice) => [choice.value, choice.label] as const)));
</script>

<template>
    <Table>
        <TableCaption class="sr-only">{{ caption }}</TableCaption>
        <TableHeader>
            <TableRow class="hover:bg-transparent">
                <TableHead scope="col" class="pl-4">Nomor</TableHead>
                <TableHead scope="col">Nama</TableHead>
                <TableHead scope="col">Departemen</TableHead>
                <TableHead scope="col">Jabatan</TableHead>
                <TableHead scope="col" class="pr-4">Status</TableHead>
            </TableRow>
        </TableHeader>
        <TableBody>
            <TableRow v-for="employee in employees" :key="employee.id">
                <TableCell class="pl-4 font-medium tabular-nums">{{ employee.employee_number }}</TableCell>
                <TableCell class="max-w-72 whitespace-normal">
                    <Link
                        :href="`/employees/${employee.id}`"
                        class="rounded-sm font-medium underline-offset-4 outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
                    >
                        {{ employee.full_name }}
                    </Link>
                    <p v-if="employee.email" class="truncate text-muted-foreground">{{ employee.email }}</p>
                </TableCell>
                <TableCell>
                    <span v-if="employee.department">{{ employee.department }}</span>
                    <span v-else class="text-muted-foreground"
                        ><span aria-hidden="true">—</span><span class="sr-only">Belum diisi</span></span
                    >
                </TableCell>
                <TableCell>
                    <span v-if="employee.position">{{ employee.position }}</span>
                    <span v-else class="text-muted-foreground"
                        ><span aria-hidden="true">—</span><span class="sr-only">Belum diisi</span></span
                    >
                </TableCell>
                <TableCell class="pr-4">
                    <StatusBadge :status="employee.status" :label="statusLabel.get(employee.status)" />
                </TableCell>
            </TableRow>
        </TableBody>
    </Table>
</template>
