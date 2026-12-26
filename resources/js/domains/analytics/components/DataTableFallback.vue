<script setup lang="ts">
import {
    Table,
    TableBody,
    TableCaption,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from '@/shared/components/ui/table';

/**
 * The numbers of a chart as a table. It is always on the page, for a screen reader to find through the
 * chart's `aria-describedby`, and it is seen when the person asks for the table.
 */
defineProps<{ id: string; caption: string; columns: string[]; rows: string[][]; visible?: boolean }>();
</script>

<template>
    <div :id="id" :class="visible ? 'rounded-md border' : 'sr-only'">
        <Table>
            <TableCaption>{{ caption }}</TableCaption>
            <TableHeader>
                <TableRow>
                    <TableHead v-for="column in columns" :key="column" scope="col">{{ column }}</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                <TableRow v-for="(row, at) in rows" :key="at">
                    <TableCell v-for="(cell, place) in row" :key="place" :class="place > 0 ? 'tabular-nums' : ''">
                        {{ cell }}
                    </TableCell>
                </TableRow>
            </TableBody>
        </Table>
    </div>
</template>
