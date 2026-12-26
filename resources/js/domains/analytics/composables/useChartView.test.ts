import { describe, expect, it } from 'vite-plus/test';

import { useChartView } from './useChartView';

describe('the view of a chart', () => {
    it('starts as a chart, and turns to a table and back when the person asks', () => {
        const view = useChartView();

        expect(view.asTable.value).toBe(false);
        expect(view.label.value).toBe('Tampilkan sebagai tabel');
        view.toggle();
        expect(view.asTable.value).toBe(true);
        expect(view.label.value).toBe('Tampilkan sebagai grafik');
        view.toggle();
        expect(view.asTable.value).toBe(false);
    });
});
