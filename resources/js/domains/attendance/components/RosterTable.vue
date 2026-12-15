<script setup lang="ts">
import { XIcon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/components/ui/table';
import { formatDay } from '@/shared/lib/format';
import { useRoster } from '../composables/useRoster';
import type { PersonChoice, RosterEntry } from '../types';

const props = defineProps<{
    tenant: string;
    week: string;
    days: string[];
    people: PersonChoice[];
    entries: RosterEntry[];
}>();

const { removal, remove } = useRoster(props.tenant, props.week, props.week);

const byCell = computed(() => {
    const cells = new Map<string, RosterEntry[]>();
    for (const entry of props.entries) {
        const key = `${entry.employee_id}:${entry.date}`;
        cells.set(key, [...(cells.get(key) ?? []), entry]);
    }

    return cells;
});
const refused = computed(() => Object.values(removal.errors)[0]);
</script>

<template>
    <Notice v-if="refused" tone="danger">{{ refused }}</Notice>

    <div class="rounded-lg border">
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead class="min-w-40">Karyawan</TableHead>
                    <TableHead v-for="day in days" :key="day" class="min-w-32">{{ formatDay(day) }}</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="person in people" :key="person.id">
                    <TableCell class="align-top font-medium">
                        {{ person.name }}
                        <span class="block text-xs font-normal text-muted-foreground">{{ person.number }}</span>
                    </TableCell>
                    <TableCell v-for="day in days" :key="day" class="align-top">
                        <ul class="flex flex-col items-start gap-1">
                            <li
                                v-for="entry in byCell.get(`${person.id}:${day}`) ?? []"
                                :key="entry.id"
                                class="flex items-center gap-1"
                            >
                                <Badge :variant="entry.day_off ? 'outline' : 'secondary'">{{ entry.label }}</Badge>
                                <Button
                                    size="icon-sm"
                                    variant="ghost"
                                    :disabled="removal.processing"
                                    :aria-label="`Hapus jadwal ${person.name} ${formatDay(day)}`"
                                    @click="remove(entry.id)"
                                >
                                    <XIcon aria-hidden="true" />
                                </Button>
                            </li>
                        </ul>
                        <span v-if="!byCell.has(`${person.id}:${day}`)" class="text-sm text-muted-foreground">—</span>
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </div>
</template>
