import { useForm } from '@inertiajs/vue3';
import { computed } from 'vue';

import { lmsRoutes } from '../api/lms';
import type { RuleKind } from '../types/lms';

export function useRuleForm(tenant: string, course: () => number) {
    const form = useForm({ tenant, kind: 'department' as RuleKind, value: '', joined_since: '' });

    function choose(kind: RuleKind) {
        form.kind = kind;
        form.value = '';
        form.clearErrors();
    }

    function save() {
        form.transform((data) => ({
            tenant,
            kind: data.kind,
            value: data.kind === 'new_hire' ? null : data.value,
            joined_since: data.kind === 'new_hire' && data.joined_since ? data.joined_since : null,
        })).post(lmsRoutes.rules(course()), {
            preserveScroll: true,
            onSuccess: () => {
                form.value = '';
                form.joined_since = '';
            },
        });
    }

    return { form, choose, save };
}

export function useEnrollmentForm(tenant: string, course: () => number) {
    const form = useForm({ tenant, employee_ids: [] as number[], due_on: '' });
    const ready = computed(() => form.employee_ids.length > 0);

    function save() {
        form.transform((data) => ({ ...data, due_on: data.due_on || null })).post(lmsRoutes.enrollments(course()), {
            preserveScroll: true,
            onSuccess: () => {
                form.employee_ids = [];
                form.due_on = '';
            },
        });
    }

    return { form, ready, save };
}
