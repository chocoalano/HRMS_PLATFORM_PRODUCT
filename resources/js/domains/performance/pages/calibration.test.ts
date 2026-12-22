/** A committee member's form when another member saves the same person first. */
import { beforeEach, describe, expect, it, vi } from 'vite-plus/test';
import { createSSRApp, h } from 'vue';
import { renderToString } from 'vue/server-renderer';

import type { ScoreRow } from '../types/performance';
import CalibrationPage from './performance/Calibration.vue';

const kept = vi.hoisted(() => ({ keys: [] as unknown[] }));

vi.mock('../components/CalibrationPanel.vue', async () => {
    const { defineComponent, getCurrentInstance } = await import('vue');

    return {
        default: defineComponent({
            props: { tenant: String, cycle: Number, person: Object },
            setup() {
                kept.keys.push(getCurrentInstance()?.vnode.key);

                return () => null;
            },
        }),
    };
});

vi.mock('@inertiajs/vue3', async () => {
    const { defineComponent } = await import('vue');

    return {
        Head: defineComponent({ setup: () => () => null }),
        Link: defineComponent({ setup: () => () => null }),
        router: {},
        usePage: () => ({ flash: {}, props: {} }),
    };
});

const row: ScoreRow = {
    employee_id: 1,
    name: 'Budi Santoso',
    number: 'E-1',
    department: 'Operasional',
    kpi: '4',
    competency: '4',
    raw_score: '4',
    calibrated_score: null,
    final_score: '4',
    potential: 'medium',
    calibrated_potential: null,
    final_potential: 'medium',
    box_number: 5,
    revision: 1,
    acknowledged_on: null,
    groups: [],
};

const panelKey = async (employee: ScoreRow) => {
    await renderToString(
        createSSRApp({
            render: () =>
                h(CalibrationPage, {
                    tenant: 't-1',
                    cycles: [{ id: 4, name: 'Semester 1', status: 'calibration' }],
                    cycle: { id: 4, name: 'Semester 1' } as never,
                    departments: null,
                    rows: [employee],
                    distribution: [],
                    person: { employee, competencies: [], summaries: [], history: [], response: null },
                }),
        }),
    );

    return kept.keys.at(-1);
};

beforeEach(() => void kept.keys.splice(0));

describe('the calibration panel', () => {
    it('stays the same panel while a person moves on, so that a refusal is shown on it', async () => {
        const opened = await panelKey(row);

        // What the redirect brings after another member saved first.
        expect(await panelKey({ ...row, revision: 2, calibrated_score: '3' })).toBe(opened);
        expect(await panelKey({ ...row, employee_id: 2 })).not.toBe(opened);
    });
});
