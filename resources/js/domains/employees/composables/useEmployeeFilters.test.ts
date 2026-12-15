import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { EVERY_STATUS, useEmployeeFilters } from './useEmployeeFilters';

const get = vi.hoisted(() => vi.fn());

vi.mock('@inertiajs/vue3', () => ({ router: { get } }));
vi.mock('@vueuse/core', () => ({ useDebounceFn: (run: () => void) => run }));

const none = { q: null, status: null, department: null, page: null };

describe('useEmployeeFilters', () => {
    beforeEach(() => get.mockReset());

    it('asks for the list with only the filters that say something, from the first page', () => {
        const filters = useEmployeeFilters(() => ({ ...none, page: 3 }));

        filters.search('  sari ');

        expect(get).toHaveBeenLastCalledWith('/employees', { q: 'sari' }, expect.anything());
        filters.filterStatus('inactive');
        expect(get).toHaveBeenLastCalledWith('/employees', { q: 'sari', status: 'inactive' }, expect.anything());
    });

    it('goes back to everyone when the filters are cleared', () => {
        const filters = useEmployeeFilters(() => ({ ...none, q: 'sari', status: 'active', department: 'HR' }));
        expect(filters.filtered.value).toBe(true);

        filters.clearFilters();

        expect(filters.status.value).toBe(EVERY_STATUS);
        expect(get).toHaveBeenLastCalledWith('/employees', {}, expect.anything());
    });

    it('exports what the list shows, not what is being typed', () => {
        const filters = useEmployeeFilters(() => ({ ...none, department: 'HR' }));

        filters.search('belum terkirim');

        expect(filters.exportFilters()).toEqual({ department: 'HR' });
    });
});
