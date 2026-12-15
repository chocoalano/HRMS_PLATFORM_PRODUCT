<script setup lang="ts">
import { computed, ref } from 'vue';

import { Button } from '@/shared/components/ui/button';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';
import { employeeRoutes } from '../api/routes';
import { exportColumns } from '../schemas/labels';

defineProps<{
    filters: Partial<Record<'q' | 'status' | 'department', string>>;
    filtered: boolean;
}>();

const chosen = ref(new Set(exportColumns.map((column) => column.value)));
/** In the order of the file, whatever order they were ticked in. */
const columns = computed(() =>
    exportColumns
        .map((column) => column.value)
        .filter((column) => chosen.value.has(column))
        .join(','),
);

function choose(column: string, wanted: boolean) {
    const next = new Set(chosen.value);
    if (wanted) {
        next.add(column);
    } else {
        next.delete(column);
    }
    chosen.value = next;
}

const format = ref('xlsx');
const formats = [
    { value: 'xlsx', label: 'Excel (.xlsx)' },
    { value: 'csv', label: 'CSV' },
    { value: 'pdf', label: 'PDF' },
];
</script>

<template>
    <!-- A form of the browser's own: the answer is a file, not a page. -->
    <form :action="employeeRoutes.exports" method="get" class="flex flex-col gap-4">
        <input v-for="(value, name) in filters" :key="name" type="hidden" :name="name" :value="value" />
        <input type="hidden" name="columns" :value="columns" />
        <input type="hidden" name="format" :value="format" />

        <div role="group" aria-labelledby="export_columns" class="flex flex-col gap-2">
            <p id="export_columns" class="text-sm font-medium">Kolom yang disertakan</p>
            <div class="grid gap-2 sm:grid-cols-2">
                <Label v-for="column in exportColumns" :key="column.value" class="font-normal">
                    <Checkbox
                        :model-value="chosen.has(column.value)"
                        @update:model-value="choose(column.value, $event === true)"
                    />
                    {{ column.label }}
                </Label>
            </div>
            <p v-if="!chosen.size" class="text-sm text-destructive">Pilih paling sedikit satu kolom.</p>
        </div>

        <div class="flex flex-col gap-2">
            <Label for="export_purpose">Keperluan</Label>
            <Textarea
                id="export_purpose"
                name="purpose"
                rows="2"
                required
                minlength="10"
                maxlength="200"
                aria-describedby="export_purpose_hint"
                placeholder="Misalnya: rekap karyawan untuk audit internal"
            />
            <p id="export_purpose_hint" class="text-sm text-muted-foreground">
                Paling sedikit 10 karakter. Dicatat di jejak audit.
            </p>
        </div>

        <div class="flex flex-wrap items-end justify-between gap-4">
            <div class="flex flex-col gap-2">
                <Label for="export_format">Format</Label>
                <OptionSelect id="export_format" v-model="format" class="w-44" :options="formats" />
            </div>
            <Button type="submit" :disabled="!chosen.size">Unduh berkas</Button>
        </div>
    </form>
</template>
