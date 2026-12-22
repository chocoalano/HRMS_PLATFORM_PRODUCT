import { router, useForm } from '@inertiajs/vue3';
import { computed, ref, watch } from 'vue';

import { performanceRoutes } from '../api/performance';
import { actionProblems, meetingProblems } from '../schemas/performance';
import type { ActionItem, ActionStatus, Meeting, MeetingStatus } from '../types/performance';

type Problems = Record<string, string | undefined>;

/** A key of its own for each new thing, so that a double click makes one. */
const key = () => Math.random().toString(36).slice(2) + Date.now().toString(36);

/** Scheduling a meeting with one's manager or a direct report. */
export function useScheduler(tenant: string) {
    const form = useForm({
        tenant,
        with_employee_id: '',
        scheduled_on: '',
        scheduled_time: '',
        agenda: '',
        client_key: '',
    });
    const open = ref(false);
    const problems = ref<Problems>({});
    const errorOf = (field: string) => problems.value[field] ?? (form.errors as Problems)[field];

    function ask(only?: number) {
        form.with_employee_id = only ? String(only) : '';
        form.scheduled_on = '';
        form.scheduled_time = '';
        form.agenda = '';
        form.client_key = key();
        form.clearErrors();
        problems.value = {};
        open.value = true;
    }

    function save() {
        problems.value = meetingProblems(form);
        if (Object.keys(problems.value).length) return;
        form.transform((data) => ({ ...data, with_employee_id: Number(data.with_employee_id) })).post(
            performanceRoutes.meetings,
            { onSuccess: () => (open.value = false) },
        );
    }

    return { form, open, errorOf, ask, save };
}

/** What both write of a meeting. What one typed is kept when the other has written in between. */
export function useMeetingContent(tenant: string, meeting: () => Meeting) {
    const loaded = () => ({
        revision: meeting().revision,
        scheduled_on: meeting().scheduled_on,
        scheduled_time: meeting().scheduled_time ?? '',
        agenda: meeting().agenda,
        shared_notes: meeting().shared_notes,
    });
    let from = loaded();
    const form = useForm({ tenant, ...from });
    const problem = ref('');

    const changed = () =>
        form.scheduled_on !== from.scheduled_on ||
        form.scheduled_time !== from.scheduled_time ||
        form.agenda !== from.agenda ||
        form.shared_notes !== from.shared_notes;

    function reload() {
        from = loaded();
        Object.assign(form, from);
        form.clearErrors();
        problem.value = '';
    }

    // The other's writing is taken in only while nothing is being written here; else the version
    // the person started from stays, and saving over the other's words is refused.
    watch(
        () => meeting().revision,
        () => {
            if (!changed()) reload();
        },
    );

    const errorOf = (field: string) => (form.errors as Problems)[field];
    const error = computed(() => problem.value || errorOf('shared_notes') || errorOf('agenda') || '');

    function save() {
        problem.value = form.scheduled_on ? '' : 'Isi tanggalnya.';
        if (problem.value) return;
        form.put(performanceRoutes.meeting(meeting().id), { preserveScroll: true, onSuccess: reload });
    }

    return { form, error, errorOf, save, reload };
}

export function usePrivateNote(tenant: string, meeting: number, written: string) {
    const form = useForm({ tenant, private_notes: written });
    const error = computed(() => (form.errors as Problems).private_notes ?? '');
    const save = () => form.put(performanceRoutes.privateNote(meeting), { preserveScroll: true });

    return { form, error, save };
}

export function useMeetingStatus(tenant: string, meeting: number) {
    const busy = ref(false);
    const cancelling = ref(false);

    function mark(status: MeetingStatus) {
        router.put(
            performanceRoutes.meetingStatus(meeting),
            { tenant, status },
            {
                preserveScroll: true,
                onStart: () => (busy.value = true),
                onFinish: () => {
                    busy.value = false;
                    cancelling.value = false;
                },
            },
        );
    }

    return { busy, cancelling, mark };
}

/** Writing, changing and ticking off what was agreed. */
export function useActionItems(tenant: string, meeting: number) {
    const form = useForm({ tenant, owner_employee_id: '', action_text: '', due_on: '', client_key: key() });
    const editing = ref<number | null>(null);
    const problems = ref<Problems>({});
    const busy = ref(false);
    const errorOf = (field: string) => problems.value[field] ?? (form.errors as Problems)[field];

    function clear() {
        editing.value = null;
        form.owner_employee_id = '';
        form.action_text = '';
        form.due_on = '';
        form.client_key = key();
        form.clearErrors();
        problems.value = {};
    }

    function edit(item: ActionItem) {
        editing.value = item.id;
        form.owner_employee_id = String(item.owner_id);
        form.action_text = item.title;
        form.due_on = item.due_on;
        form.clearErrors();
        problems.value = {};
    }

    function save() {
        problems.value = actionProblems(form);
        if (Object.keys(problems.value).length) return;
        const shaped = form.transform((data) => ({ ...data, owner_employee_id: Number(data.owner_employee_id) }));
        const done = { preserveScroll: true, onSuccess: clear };
        if (editing.value === null) shaped.post(performanceRoutes.actionItems(meeting), done);
        else shaped.put(performanceRoutes.actionItem(editing.value), done);
    }

    function mark(item: number, status: ActionStatus) {
        router.put(
            performanceRoutes.actionStatus(item),
            { tenant, status },
            {
                preserveScroll: true,
                onStart: () => (busy.value = true),
                onFinish: () => (busy.value = false),
            },
        );
    }

    return { form, editing, busy, errorOf, edit, clear, save, mark };
}
