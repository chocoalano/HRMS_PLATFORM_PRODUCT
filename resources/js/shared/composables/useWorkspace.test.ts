import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { useWorkspace } from './useWorkspace';

const inertia = vi.hoisted(() => ({ auth: {} as Record<string, unknown>, post: vi.fn() }));

vi.mock('@inertiajs/vue3', () => ({
    router: { post: inertia.post },
    usePage: () => ({ props: { auth: inertia.auth } }),
}));

const sentosa = { id: 'uuid-2', name: 'Sentosa', slug: 'sentosa' };

describe('useWorkspace', () => {
    beforeEach(() => {
        inertia.post.mockReset();
        inertia.auth = {
            tenant: { name: 'Maju Jaya', slug: 'maju-jaya' },
            tenants: [{ id: 'uuid-1', name: 'Maju Jaya', slug: 'maju-jaya' }, sentosa],
            can: { 'employees.view': true, 'employees.create': false },
        };
    });

    it('says which tenant the person works in and which they may choose', () => {
        const { tenant, tenants } = useWorkspace();

        expect(tenant.value?.name).toBe('Maju Jaya');
        expect(tenants.value).toContainEqual(sentosa);
    });

    it('asks the server for another tenant by the platform id', () => {
        useWorkspace().choose('uuid-2');

        expect(inertia.post).toHaveBeenCalledWith('/workspace', { tenant: 'uuid-2' }, expect.anything());
    });

    it('names the tenant being switched to until the server has answered', () => {
        const workspace = useWorkspace();
        workspace.choose('uuid-2');
        const visit = inertia.post.mock.calls[0]?.[2] as { onStart: () => void; onFinish: () => void };

        visit.onStart();
        expect(workspace.choosing.value).toBe('uuid-2');
        visit.onFinish();
        expect(workspace.choosing.value).toBeNull();
    });

    it('answers what the person may do', () => {
        const { can } = useWorkspace();

        expect(can('employees.view')).toBe(true);
        expect(can('employees.create')).toBe(false);
    });
});
