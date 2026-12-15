import { router } from '@inertiajs/vue3';
import { useDebounceFn } from '@vueuse/core';
import { computed, ref } from 'vue';

import { employeeRoutes } from '../api/routes';
import type { EmployeeFilters } from '../types';

/** A tab needs a value, so "every status" has one of its own. */
export const EVERY_STATUS = 'all';

/** The search and filters of the list: what is being typed, and what `applied` says it shows. */
export function useEmployeeFilters(applied: () => EmployeeFilters) {
    const q = ref(applied().q ?? '');
    const status = ref<string>(applied().status ?? EVERY_STATUS);
    const department = ref(applied().department ?? '');
    const filtered = computed(() => Boolean(applied().q || applied().status || applied().department));

    /** The query of the list as filtered now. Leaving `page` out starts again at the first page. */
    function query(): Record<string, string> {
        const values: Record<string, string> = {
            q: q.value.trim(),
            status: status.value === EVERY_STATUS ? '' : status.value,
            department: department.value.trim(),
        };

        return Object.fromEntries(Object.entries(values).filter(([, value]) => value !== ''));
    }

    function apply() {
        router.get(employeeRoutes.list, query(), { preserveState: true, preserveScroll: true, replace: true });
    }

    const applyWhileTyping = useDebounceFn(apply, 350);

    function search(value: string | number) {
        q.value = String(value);
        void applyWhileTyping();
    }

    function filterDepartment(value: string | number) {
        department.value = String(value);
        void applyWhileTyping();
    }

    function filterStatus(value: unknown) {
        if (typeof value !== 'string') {
            return;
        }
        status.value = value;
        apply();
    }

    function clearFilters() {
        q.value = '';
        status.value = EVERY_STATUS;
        department.value = '';
        apply();
    }

    /** The filters the list shows, which an export carries. Not what is still being typed. */
    function exportFilters(): Partial<Record<'q' | 'status' | 'department', string>> {
        const shown = applied();

        return Object.fromEntries(
            (['q', 'status', 'department'] as const).flatMap((key) => (shown[key] ? [[key, shown[key]]] : [])),
        );
    }

    return {
        q,
        status,
        department,
        filtered,
        apply,
        search,
        filterDepartment,
        filterStatus,
        clearFilters,
        exportFilters,
    };
}
