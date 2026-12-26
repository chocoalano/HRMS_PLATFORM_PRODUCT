/** The filter of the trail is a visit to the same page with the filter in its address. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { emptyFilters } from '../schemas/audit';
import { useTrail } from './useTrail';

const visits = vi.hoisted(() => ({ get: vi.fn() }));

vi.mock('@inertiajs/vue3', () => ({ router: { get: visits.get } }));

beforeEach(() => visits.get.mockReset());

describe('filtering the trail', () => {
    it('visits the trail with only what was filled in', () => {
        const { filters, apply } = useTrail({ ...emptyFilters(), category: 'export' });
        filters.actor = 'sub-1';
        apply();

        expect(visits.get).toHaveBeenCalledTimes(1);
        expect(visits.get.mock.calls[0]![0]).toBe('/audit/trail');
        expect(visits.get.mock.calls[0]![1]).toEqual({ category: 'export', actor: 'sub-1' });
        expect(visits.get.mock.calls[0]![2]).toMatchObject({ preserveScroll: true });
    });

    it('begins again from the newest rows when the filter changes', () => {
        const { filters, apply } = useTrail(emptyFilters());
        filters.action = 'employee.updated';
        apply();

        expect(visits.get.mock.calls[0]![1]).not.toHaveProperty('before');
    });

    it('goes on from the cursor with the filter kept', () => {
        const { next } = useTrail({ ...emptyFilters(), category: 'security' });
        next(42);

        expect(visits.get.mock.calls[0]![1]).toEqual({ category: 'security', before: 42 });
    });

    it('clears the filter, and asks for the bare trail', () => {
        const { filters, reset } = useTrail({ ...emptyFilters(), category: 'export' });
        reset();

        expect(visits.get.mock.calls[0]![1]).toEqual({});
        expect(filters.category).toBe('');
    });

    it('says whether a filter is in force', () => {
        const none = useTrail(emptyFilters());
        const some = useTrail({ ...emptyFilters(), correlation_id: 'c-1' });

        expect(none.active.value).toBe(false);
        expect(some.active.value).toBe(true);
    });
});
