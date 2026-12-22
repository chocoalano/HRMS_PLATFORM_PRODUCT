<script setup lang="ts">
import { DownloadIcon } from '@lucide/vue';

import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import {
    Table,
    TableBody,
    TableCaption,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from '@/shared/components/ui/table';

defineProps<{
    title: string;
    description: string;
    columns: string[];
    rows: (string | number)[][];
    empty: string;
    /** Where this table is downloaded as CSV. */
    file?: string;
}>();
</script>

<template>
    <Card>
        <CardHeader class="flex flex-row flex-wrap items-start justify-between gap-3">
            <div class="min-w-0 flex-1">
                <h2 class="text-base font-medium">{{ title }}</h2>
                <CardDescription>{{ description }}</CardDescription>
            </div>
            <Button v-if="file" as-child variant="outline" size="sm">
                <a :href="file" download :aria-label="`Unduh CSV ${title}`">
                    <DownloadIcon aria-hidden="true" />
                    CSV
                </a>
            </Button>
        </CardHeader>
        <CardContent>
            <p v-if="!rows.length" class="text-sm text-muted-foreground">{{ empty }}</p>
            <Table v-else>
                <TableCaption class="sr-only">{{ title }}</TableCaption>
                <TableHeader>
                    <TableRow class="hover:bg-transparent">
                        <TableHead
                            v-for="(column, at) in columns"
                            :key="column"
                            scope="col"
                            :class="at ? 'text-right' : ''"
                        >
                            {{ column }}
                        </TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    <TableRow v-for="(row, index) in rows" :key="index">
                        <TableCell
                            v-for="(cell, at) in row"
                            :key="at"
                            :class="at ? 'text-right tabular-nums' : 'max-w-48 break-words whitespace-normal'"
                        >
                            {{ cell }}
                        </TableCell>
                    </TableRow>
                </TableBody>
            </Table>
        </CardContent>
    </Card>
</template>
