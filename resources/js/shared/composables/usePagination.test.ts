import { describe, expect, it } from 'vite-plus/test';

import { usePagination } from './usePagination';

const link = (label: string) => ({ url: null, label, active: false });

describe('usePagination', () => {
    it('names the first and last link and keeps the numbers between', () => {
        const links = [link('&laquo; Previous'), link('1'), link('2'), link('Next &raquo;')];
        const { isEdge, pageLabel } = usePagination(() => links);

        expect(links.map((each, index) => pageLabel(each, index))).toEqual(['Sebelumnya', '1', '2', 'Berikutnya']);
        expect(links.map((_, index) => isEdge(index))).toEqual([true, false, false, true]);
    });
});
