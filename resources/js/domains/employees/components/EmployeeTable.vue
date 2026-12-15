<script setup lang="ts">
import { employeeRoutes } from '../api/routes';
import { Link } from '@inertiajs/vue3';
import { computed } from 'vue';

import AccessBadge from '../components/AccessBadge.vue';
import PersonAvatar from '@/shared/components/layout/PersonAvatar.vue';
import StatusBadge from '../components/StatusBadge.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Checkbox } from '@/shared/components/ui/checkbox';
import {
    Table,
    TableBody,
    TableCaption,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from '@/shared/components/ui/table';
import { canGrant, inSelectAll } from '../schemas/access';
import { emailProblemLabels } from '../schemas/labels';
import type { Choice } from '@/shared/types';
import type { EmployeeStatus, ListedEmployee } from '../types';

const props = defineProps<{
    employees: ListedEmployee[];
    /** Whether rows can be ticked to give access. */
    selectable: boolean;
    statuses: Choice<EmployeeStatus>[];
    /** Read by screen readers only: what the rows are. */
    caption: string;
}>();

const selected = defineModel<number[]>('selected', { default: () => [] });

const selectAllIds = computed(() => props.employees.filter(inSelectAll).map((employee) => employee.id));
const allSelected = computed(
    () => selectAllIds.value.length > 0 && selectAllIds.value.every((id) => selected.value.includes(id)),
);

function selectAll(checked: unknown) {
    selected.value = checked === true ? selectAllIds.value : [];
}

function select(id: number, checked: unknown) {
    selected.value = checked === true ? [...selected.value, id] : selected.value.filter((other) => other !== id);
}

const statusLabel = computed(() => new Map(props.statuses.map((choice) => [choice.value, choice.label] as const)));
</script>

<template>
    <!-- On a phone each row stacks, so the status stays on screen. -->
    <Table class="max-sm:block">
        <TableCaption class="sr-only">{{ caption }}</TableCaption>
        <TableHeader class="bg-muted max-sm:hidden">
            <TableRow class="hover:bg-transparent">
                <TableHead v-if="selectable" scope="col" class="w-10 pl-5">
                    <Checkbox
                        aria-label="Pilih semua di halaman ini"
                        :model-value="allSelected"
                        :disabled="selectAllIds.length === 0"
                        @update:model-value="selectAll"
                    />
                </TableHead>
                <TableHead scope="col" class="pl-5">Karyawan</TableHead>
                <TableHead scope="col">Nomor</TableHead>
                <TableHead scope="col">Departemen</TableHead>
                <TableHead scope="col">Jabatan</TableHead>
                <TableHead scope="col">Status</TableHead>
                <TableHead scope="col" class="pr-5">Akses login</TableHead>
            </TableRow>
        </TableHeader>
        <TableBody class="max-sm:block">
            <TableRow
                v-for="employee in employees"
                :key="employee.id"
                class="max-sm:flex max-sm:flex-wrap max-sm:items-center max-sm:pb-2"
            >
                <TableCell v-if="selectable" class="w-10 pl-5 max-sm:pt-3 max-sm:pb-0 max-sm:pl-4">
                    <Checkbox
                        :aria-label="`Pilih ${employee.full_name}`"
                        :model-value="selected.includes(employee.id)"
                        :disabled="!canGrant(employee)"
                        @update:model-value="(checked) => select(employee.id, checked)"
                    />
                </TableCell>
                <TableCell
                    class="py-3 pl-5 max-sm:pb-0"
                    :class="selectable ? 'max-sm:w-[calc(100%-3rem)] max-sm:pl-2' : 'max-sm:w-full max-sm:pl-4'"
                >
                    <div class="flex items-center gap-3">
                        <PersonAvatar :name="employee.full_name" />
                        <div class="min-w-0 max-sm:break-all max-sm:whitespace-normal">
                            <Link
                                :href="employeeRoutes.show(employee.id)"
                                class="block max-w-72 truncate rounded-sm font-medium underline-offset-4 outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
                            >
                                {{ employee.full_name }}
                            </Link>
                            <p v-if="employee.email" class="max-w-72 truncate text-muted-foreground">
                                {{ employee.email }}
                            </p>
                        </div>
                    </div>
                </TableCell>
                <TableCell class="tabular-nums max-sm:py-1 max-sm:pl-16">{{ employee.employee_number }}</TableCell>
                <TableCell class="max-sm:py-1" :class="{ 'max-sm:hidden': !employee.department }">
                    <span v-if="employee.department">{{ employee.department }}</span>
                    <span v-else class="text-muted-foreground"
                        ><span aria-hidden="true">—</span><span class="sr-only">Belum diisi</span></span
                    >
                </TableCell>
                <TableCell class="max-sm:py-1" :class="{ 'max-sm:hidden': !employee.position }">
                    <span v-if="employee.position">{{ employee.position }}</span>
                    <span v-else class="text-muted-foreground"
                        ><span aria-hidden="true">—</span><span class="sr-only">Belum diisi</span></span
                    >
                </TableCell>
                <TableCell class="max-sm:py-1 max-sm:pl-16">
                    <StatusBadge :status="employee.status" :label="statusLabel.get(employee.status)" />
                </TableCell>
                <TableCell class="pr-5 max-sm:py-1">
                    <div class="flex flex-wrap items-center gap-1.5">
                        <Badge v-if="employee.email_problem" variant="destructive">
                            {{ emailProblemLabels[employee.email_problem] }}
                        </Badge>
                        <AccessBadge :state="employee.access.state" />
                    </div>
                    <p
                        v-if="employee.access.message"
                        class="mt-1 max-w-56 text-xs whitespace-normal text-muted-foreground"
                    >
                        {{ employee.access.message }}
                    </p>
                </TableCell>
            </TableRow>
        </TableBody>
    </Table>
</template>
