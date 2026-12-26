<script setup lang="ts">
import { PlusIcon, Trash2Icon } from '@lucide/vue';
import { computed } from 'vue';

import { Button } from '@/shared/components/ui/button';
import { Input } from '@/shared/components/ui/input';
import { OptionSelect } from '@/shared/components/ui/select';
import { fieldLabel } from '../schemas/labels';
import { blankFilter, operandOf, operatorsFor, outOfScope, typedOperand, withOperator } from '../schemas/report';
import type { OfferedField, Operand, Reach, ReportFilter } from '../types';
import OperandInput from './OperandInput.vue';

/**
 * The conditions that narrow a report. They only narrow: what a person's view does not reach stays out,
 * and a filter that names such a thing says so instead of showing nothing.
 */
const props = defineProps<{ fields: OfferedField[]; reach: Reach; idPrefix?: string }>();

const filters = defineModel<ReportFilter[]>({ required: true });

const prefix = computed(() => props.idPrefix ?? 'filter');
const outside = computed(() => outOfScope(filters.value, props.reach));
const fieldOf = (name: string): OfferedField => props.fields.find((field) => field.name === name) ?? props.fields[0]!;

function replace(at: number, next: ReportFilter) {
    filters.value = filters.value.map((filter, index) => (index === at ? next : filter));
}

function add() {
    const first = props.fields[0];
    if (first) filters.value = [...filters.value, blankFilter(first)];
}

function remove(at: number) {
    filters.value = filters.value.filter((_, index) => index !== at);
}

/** The values of a set, as one line of words separated by commas. */
const typedSet = (filter: ReportFilter) => (filter.op === 'in' ? filter.values.map(typedOperand).join(', ') : '');

function setValues(at: number, filter: ReportFilter, typed: string) {
    const kind = fieldOf(filter.field).kind;
    const values = typed
        .split(',')
        .map((part) => operandOf(kind, part))
        .filter((operand): operand is Operand => operand !== null);
    replace(at, { op: 'in', field: filter.field, values });
}
</script>

<template>
    <div class="flex flex-col gap-3">
        <p v-if="filters.length === 0" class="text-sm text-muted-foreground">
            Belum ada filter. Filter hanya mempersempit data yang memang boleh Anda lihat.
        </p>
        <ul v-else class="flex flex-col gap-3">
            <li
                v-for="(filter, at) in filters"
                :key="at"
                class="flex flex-col gap-2 rounded-lg border p-3"
                :data-outside="outside.includes(at) || undefined"
            >
                <div class="grid gap-2 sm:grid-cols-[1fr_1fr_2fr_auto]">
                    <OptionSelect
                        :id="`${prefix}-${at}-field`"
                        :aria-label="`Bidang filter ${at + 1}`"
                        :model-value="filter.field"
                        :options="fields.map((field) => ({ value: field.name, label: fieldLabel(field.name) }))"
                        @update:model-value="(name) => replace(at, blankFilter(fieldOf(name)))"
                    />
                    <OptionSelect
                        :id="`${prefix}-${at}-op`"
                        :aria-label="`Syarat filter ${at + 1}`"
                        :model-value="filter.op"
                        :options="operatorsFor(fieldOf(filter.field).kind)"
                        @update:model-value="
                            (op) => replace(at, withOperator(filter, op as ReportFilter['op'], fieldOf(filter.field)))
                        "
                    />
                    <div class="flex flex-wrap items-center gap-2">
                        <OperandInput
                            v-if="filter.op === 'is'"
                            :id="`${prefix}-${at}-value`"
                            :kind="fieldOf(filter.field).kind"
                            :label="`Nilai filter ${at + 1}`"
                            :model-value="filter.value"
                            @update:model-value="(value) => value && replace(at, { ...filter, value })"
                        />
                        <Input
                            v-else-if="filter.op === 'in'"
                            :id="`${prefix}-${at}-values`"
                            :aria-label="`Nilai filter ${at + 1}, dipisah koma`"
                            :model-value="typedSet(filter)"
                            @update:model-value="(typed) => setValues(at, filter, String(typed))"
                        />
                        <template v-else>
                            <OperandInput
                                :id="`${prefix}-${at}-from`"
                                :kind="fieldOf(filter.field).kind"
                                :label="`Dari, filter ${at + 1}`"
                                :model-value="filter.from"
                                @update:model-value="(from) => from && replace(at, { ...filter, from })"
                            />
                            <OperandInput
                                :id="`${prefix}-${at}-to`"
                                :kind="fieldOf(filter.field).kind"
                                :label="`Sampai, filter ${at + 1}`"
                                :model-value="filter.to"
                                @update:model-value="(to) => to && replace(at, { ...filter, to })"
                            />
                        </template>
                    </div>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        :aria-label="`Hapus filter ${at + 1}`"
                        @click="remove(at)"
                    >
                        <Trash2Icon aria-hidden="true" />
                    </Button>
                </div>
                <p v-if="outside.includes(at)" role="note" class="text-sm text-amber-700 dark:text-amber-400">
                    Filter cabang ini di luar lingkup Anda, jadi hasilnya kosong. Tampilan Anda tidak melebar karena
                    filter.
                </p>
            </li>
        </ul>
        <div>
            <Button type="button" variant="outline" size="sm" :disabled="fields.length === 0" @click="add">
                <PlusIcon aria-hidden="true" />
                Tambah filter
            </Button>
        </div>
    </div>
</template>
