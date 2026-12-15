import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { nextTick, ref } from 'vue';

import { useEmployeeActions, useEmployeeListActions } from './useEmployeeActions';

type Sent = { method: string; url: string; data: Record<string, unknown> };

const sent = vi.hoisted(() => [] as Sent[]);

vi.mock('@inertiajs/vue3', async () => {
    const { reactive } = await import('vue');

    return {
        useForm: (initial: Record<string, unknown>) => {
            const send = (method: string) => (url: string, options?: { onSuccess?: () => void }) => {
                const data = Object.fromEntries(Object.keys(initial).map((key) => [key, form[key]]));
                sent.push({ method, url, data });
                options?.onSuccess?.();
            };
            const form: Record<string, unknown> = reactive({
                ...initial,
                processing: false,
                errors: {},
                post: send('post'),
                put: send('put'),
                delete: send('delete'),
            });

            return form;
        },
    };
});

describe('employee actions', () => {
    beforeEach(() => {
        sent.length = 0;
    });

    it('invites the ticked employees, then lets go of the ticks', () => {
        const actions = useEmployeeListActions('tenant-1', () => [1, 2, 3]);
        actions.selected.value = [2, 3];

        actions.invite(false);

        expect(sent).toEqual([
            { method: 'post', url: '/employee-access', data: { tenant: 'tenant-1', employees: [2, 3], all: false } },
        ]);
        expect(actions.selected.value).toEqual([]);
    });

    it('invites everyone without naming anyone', () => {
        const actions = useEmployeeListActions('tenant-1', () => [1]);
        actions.selected.value = [1];

        actions.invite(true);

        expect(sent[0]?.data).toEqual({ tenant: 'tenant-1', employees: [], all: true });
    });

    it('starts over when the list shows other rows', async () => {
        const rows = ref([1, 2]);
        const actions = useEmployeeListActions('tenant-1', () => rows.value);
        actions.selected.value = [1];

        rows.value = [3, 4];
        await nextTick();

        expect(actions.selected.value).toEqual([]);
    });

    it('sends each action on one record to its own address, for the tenant of the page', () => {
        const actions = useEmployeeActions('tenant-1', () => 9);

        actions.destroy();
        actions.grant();
        actions.revoke();
        actions.unlink();
        actions.link(4);

        expect(sent.map(({ method, url }) => `${method} ${url}`)).toEqual([
            'delete /employees/9',
            'post /employees/9/access',
            'delete /employees/9/access',
            'delete /employees/9/account',
            'put /employees/9/account',
        ]);
        expect(sent.every(({ data }) => data.tenant === 'tenant-1')).toBe(true);
        expect(sent[4]?.data).toEqual({ tenant: 'tenant-1', user_id: 4 });
    });
});
