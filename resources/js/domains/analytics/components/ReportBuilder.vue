<script setup lang="ts">
import { PlusIcon, Trash2Icon } from '@lucide/vue';
import { computed, ref, watch } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Button } from '@/shared/components/ui/button';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { Tabs, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { aggregateLabels, classHints, columnLabel, datasetLabel, fieldLabel } from '../schemas/labels';
import { blankSpec, classOfSpec, columnsOf, sanitize } from '../schemas/report';
import type { AggregateFn, Aggregation, Dataset, Order, Reach, ReportFilter, ReportSpec } from '../types';
import ClassificationBadge from './ClassificationBadge.vue';
import FieldPicker from './FieldPicker.vue';
import FilterEditor from './FilterEditor.vue';

/**
 * Composing a report from what its dataset lists. Only the fields of the allowlist are offered, each with
 * how sensitive it is; what a saved report names that is no longer offered is dropped, and said so.
 */
const props = defineProps<{
    datasets: Dataset[];
    reach: Reach;
    initial: { name: string; spec: ReportSpec };
    errors: Record<string, string | undefined>;
    processing: boolean;
    submitLabel?: string;
}>();

const emit = defineEmits<{ submit: [payload: { name: string; spec: ReportSpec }] }>();

const start = sanitize(props.initial.spec, props.datasets);
const dataset = ref(
    props.datasets.find((one) => one.key === props.initial.spec.dataset)?.key ?? props.datasets[0]?.key ?? '',
);
const name = ref(props.initial.name);
const shape = ref<'detail' | 'summary'>(
    start.spec.group_by.length || start.spec.aggregates.length ? 'summary' : 'detail',
);
const fields = ref(start.spec.fields);
const groupBy = ref(start.spec.group_by);
const aggregates = ref<Aggregation[]>(start.spec.aggregates);
const filters = ref<ReportFilter[]>(start.spec.filters);
const order = ref<Order[]>(start.spec.order_by);
const retain = ref(props.initial.spec.retain_days ? String(props.initial.spec.retain_days) : '');
/** What the saved report named that the list no longer offers. */
const dropped = start.dropped;

const current = computed(() => props.datasets.find((one) => one.key === dataset.value));
const offered = computed(() => current.value?.fields ?? []);
const numeric = computed(() => offered.value.filter((field) => field.kind === 'int' || field.kind === 'money'));

const shaped = computed<ReportSpec>(() => ({
    ...blankSpec(dataset.value),
    fields: shape.value === 'detail' ? fields.value : [],
    group_by: shape.value === 'summary' ? groupBy.value : [],
    aggregates: shape.value === 'summary' ? aggregates.value : [],
}));
const spec = computed<ReportSpec>(() => ({
    ...shaped.value,
    filters: filters.value,
    order_by: order.value.filter((one) => columnsOf(shaped.value).includes(one.field)),
    retain_days: retain.value.trim() === '' ? null : Number(retain.value),
}));
const reportClass = computed(() => classOfSpec(spec.value, props.datasets));
const columns = computed(() => columnsOf(spec.value));

// What was chosen of one dataset says nothing of another.
watch(dataset, () => {
    fields.value = [];
    groupBy.value = [];
    aggregates.value = [];
    filters.value = [];
    order.value = [];
});

const functions = (Object.keys(aggregateLabels) as AggregateFn[]).map((value) => ({
    value,
    label: aggregateLabels[value],
}));

function addAggregate() {
    aggregates.value = [...aggregates.value, { function: 'count' }];
}

function changeAggregate(at: number, change: Partial<Aggregation>) {
    aggregates.value = aggregates.value.map((one, index) => {
        if (index !== at) return one;
        const next = { ...one, ...change };

        return next.function === 'count'
            ? { function: 'count' as const }
            : { ...next, field: next.field ?? numeric.value[0]?.name };
    });
}

function setOrder(field: string) {
    order.value = field ? [{ field, direction: order.value[0]?.direction ?? 'asc' }] : [];
}

const message = (field: string) => props.errors[field];
const submit = () => emit('submit', { name: name.value, spec: spec.value });
</script>

<template>
    <form class="flex flex-col gap-6" @submit.prevent="submit">
        <FormField id="report-name" v-slot="field" label="Nama laporan" required :error="message('name')">
            <Input
                id="report-name"
                v-model="name"
                maxlength="120"
                :aria-invalid="field.invalid"
                :aria-describedby="field.describedby"
            />
        </FormField>

        <FormField id="report-dataset" label="Sumber data" :error="message('dataset')">
            <OptionSelect
                id="report-dataset"
                v-model="dataset"
                :options="datasets.map((one) => ({ value: one.key, label: datasetLabel(one.key) }))"
            />
        </FormField>

        <Notice v-if="dropped.length" tone="warning">
            Bagian berikut pada laporan ini tidak lagi tersedia dan dilepas dari susunan:
            {{ dropped.join(', ') }}. Simpan untuk membuat versi baru tanpa bagian itu.
        </Notice>

        <section class="flex flex-col gap-3" aria-labelledby="builder-shape">
            <h3 id="builder-shape" class="text-sm font-medium">Bentuk laporan</h3>
            <Tabs v-model="shape">
                <TabsList>
                    <TabsTrigger value="detail">Rinci</TabsTrigger>
                    <TabsTrigger value="summary">Ringkasan</TabsTrigger>
                </TabsList>
            </Tabs>
            <template v-if="shape === 'detail'">
                <p class="text-sm text-muted-foreground">Satu baris untuk tiap data. Pilih kolom yang ditampilkan.</p>
                <FieldPicker v-model="fields" :fields="offered" id-prefix="field" />
            </template>
            <template v-else>
                <p class="text-sm text-muted-foreground">Kelompokkan data, lalu hitung angka untuk tiap kelompok.</p>
                <h4 class="text-sm font-medium">Kelompokkan menurut</h4>
                <FieldPicker v-model="groupBy" :fields="offered" id-prefix="group" />
                <h4 class="text-sm font-medium">Hitung</h4>
                <ul class="flex flex-col gap-2">
                    <li v-for="(one, at) in aggregates" :key="at" class="grid gap-2 sm:grid-cols-[1fr_1fr_auto]">
                        <OptionSelect
                            :id="`aggregate-${at}-function`"
                            :aria-label="`Jenis hitungan ${at + 1}`"
                            :model-value="one.function"
                            :options="functions"
                            @update:model-value="(value) => changeAggregate(at, { function: value as AggregateFn })"
                        />
                        <OptionSelect
                            v-if="one.function !== 'count'"
                            :id="`aggregate-${at}-field`"
                            :aria-label="`Bidang hitungan ${at + 1}`"
                            :model-value="one.field ?? ''"
                            :options="numeric.map((field) => ({ value: field.name, label: fieldLabel(field.name) }))"
                            @update:model-value="(value) => changeAggregate(at, { field: value })"
                        />
                        <span v-else />
                        <Button
                            type="button"
                            variant="ghost"
                            size="icon"
                            :aria-label="`Hapus hitungan ${at + 1}`"
                            @click="aggregates = aggregates.filter((_, index) => index !== at)"
                        >
                            <Trash2Icon aria-hidden="true" />
                        </Button>
                    </li>
                </ul>
                <div>
                    <Button type="button" variant="outline" size="sm" @click="addAggregate">
                        <PlusIcon aria-hidden="true" />
                        Tambah hitungan
                    </Button>
                </div>
            </template>
            <p v-if="message('spec')" class="text-sm text-destructive">{{ message('spec') }}</p>
        </section>

        <section class="flex flex-col gap-3" aria-labelledby="builder-filters">
            <h3 id="builder-filters" class="text-sm font-medium">Filter</h3>
            <FilterEditor v-model="filters" :fields="offered" :reach="reach" id-prefix="saved-filter" />
        </section>

        <section class="grid gap-4 sm:grid-cols-2" aria-labelledby="builder-order">
            <h3 id="builder-order" class="sr-only">Urutan dan masa simpan</h3>
            <FormField id="report-order" label="Urutkan menurut">
                <OptionSelect
                    id="report-order"
                    :model-value="order[0]?.field ?? ''"
                    :options="[
                        { value: '', label: 'Tanpa urutan' },
                        ...columns.map((column) => ({ value: column, label: columnLabel(column) })),
                    ]"
                    @update:model-value="setOrder"
                />
            </FormField>
            <FormField id="report-direction" label="Arah urutan">
                <OptionSelect
                    id="report-direction"
                    :disabled="order.length === 0"
                    :model-value="order[0]?.direction ?? 'asc'"
                    :options="[
                        { value: 'asc', label: 'Naik' },
                        { value: 'desc', label: 'Turun' },
                    ]"
                    @update:model-value="
                        (value) => (order = order.map((one) => ({ ...one, direction: value as Order['direction'] })))
                    "
                />
            </FormField>
            <FormField
                id="report-retain"
                label="Simpan berkas (hari)"
                hint="Kosong berarti mengikuti pengaturan organisasi. Paling lama 30 hari."
                :error="message('retain_days')"
            >
                <Input id="report-retain" v-model="retain" type="number" min="1" max="30" inputmode="numeric" />
            </FormField>
        </section>

        <div class="flex flex-wrap items-center justify-between gap-3 rounded-lg border bg-muted/30 p-3">
            <p class="flex items-center gap-2 text-sm">
                Kelas laporan
                <ClassificationBadge :value="reportClass" />
            </p>
            <p class="text-sm text-muted-foreground">{{ classHints[reportClass] }}</p>
        </div>

        <div class="flex justify-end">
            <Button type="submit" :disabled="processing || datasets.length === 0" :aria-busy="processing">
                <Spinner v-if="processing" />
                {{ submitLabel ?? 'Simpan laporan' }}
            </Button>
        </div>
    </form>
</template>
