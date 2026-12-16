<script lang="ts" setup>
import type { CalendarRootEmits, CalendarRootProps, DateValue } from 'reka-ui';
import type { HTMLAttributes, Ref } from 'vue';
import { today } from '@internationalized/date';
import { reactiveOmit, useVModel } from '@vueuse/core';
import { cn } from 'cn';
import { CalendarRoot, useDateFormatter, useForwardPropsEmits, useLocale } from 'reka-ui';
import { createYear, createYearRange, toDate } from 'reka-ui/date';
import { computed, toRef, watch } from 'vue';

import { OptionSelect } from '@/shared/components/ui/select';
import { timeZone } from '@/shared/lib/format';
import {
    CalendarCell,
    CalendarCellTrigger,
    CalendarGrid,
    CalendarGridBody,
    CalendarGridHead,
    CalendarGridRow,
    CalendarHeadCell,
    CalendarHeader,
    CalendarNextButton,
    CalendarPrevButton,
} from '.';

/** A month grid whose month and year are picked from lists, for dates far from today. */
const props = defineProps<CalendarRootProps & { class?: HTMLAttributes['class'] }>();
const emits = defineEmits<CalendarRootEmits>();

const delegatedProps = reactiveOmit(props, 'class', 'placeholder');

const placeholder = useVModel(props, 'placeholder', emits, {
    passive: true,
    defaultValue: props.defaultPlaceholder ?? today(timeZone()),
}) as Ref<DateValue>;

const locale = useLocale(toRef(() => props.locale));
const formatter = useDateFormatter(locale.value);
watch(locale, (value) => formatter.setLocale(value));

const months = computed(() =>
    createYear({ dateObj: placeholder.value }).map((month) => ({
        value: String(month.month),
        label: formatter.custom(toDate(month), { month: 'long', calendar: month.calendar.identifier }),
    })),
);

// Around today, not around what is shown: the list must not shift while someone picks from it.
const years = computed(() => {
    const now = today(timeZone());

    return createYearRange({
        start: props.minValue ?? now.cycle('year', -90),
        end: props.maxValue ?? now.cycle('year', 20),
    }).map((year) => ({ value: String(year.year), label: String(year.year) }));
});

const forwarded = useForwardPropsEmits(delegatedProps, emits);
</script>

<template>
    <CalendarRoot
        v-slot="{ grid, weekDays }"
        v-bind="forwarded"
        v-model:placeholder="placeholder"
        data-slot="calendar"
        calendar-label="Kalender"
        :class="
            cn(
                'p-3 [--cell-radius:var(--radius-md)] [--cell-size:--spacing(8)] group/calendar bg-background in-data-[slot=card-content]:bg-transparent in-data-[slot=popover-content]:bg-transparent',
                props.class,
            )
        "
    >
        <CalendarHeader class="justify-between gap-1 px-0 pt-0">
            <CalendarPrevButton aria-label="Bulan sebelumnya" />
            <div class="flex items-center gap-1">
                <OptionSelect
                    aria-label="Bulan"
                    size="sm"
                    :options="months"
                    :model-value="String(placeholder.month)"
                    @update:model-value="(month) => (placeholder = placeholder.set({ month: Number(month) }))"
                />
                <OptionSelect
                    aria-label="Tahun"
                    size="sm"
                    :options="years"
                    :model-value="String(placeholder.year)"
                    @update:model-value="(year) => (placeholder = placeholder.set({ year: Number(year) }))"
                />
            </div>
            <CalendarNextButton aria-label="Bulan berikutnya" />
        </CalendarHeader>

        <div class="mt-4 flex flex-col gap-y-4">
            <CalendarGrid v-for="month in grid" :key="month.value.toString()">
                <CalendarGridHead>
                    <CalendarGridRow>
                        <CalendarHeadCell v-for="day in weekDays" :key="day">{{ day }}</CalendarHeadCell>
                    </CalendarGridRow>
                </CalendarGridHead>
                <CalendarGridBody>
                    <CalendarGridRow
                        v-for="(weekDates, index) in month.rows"
                        :key="`weekDate-${index}`"
                        class="mt-2 w-full"
                    >
                        <CalendarCell v-for="weekDate in weekDates" :key="weekDate.toString()" :date="weekDate">
                            <CalendarCellTrigger :day="weekDate" :month="month.value" />
                        </CalendarCell>
                    </CalendarGridRow>
                </CalendarGridBody>
            </CalendarGrid>
        </div>
    </CalendarRoot>
</template>
