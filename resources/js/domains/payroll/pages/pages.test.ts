/** What the payroll schemas say about a period: where it is, what comes next, and why it cannot be locked. */
import { describe, expect, it } from 'vite-plus/test';

import {
    componentLabels,
    deliveryStateLabels,
    exceptionLabels,
    exceptionRefusal,
    lockBlock,
    nextStep,
    stateLabels,
} from '../schemas/labels';

describe('where a period is', () => {
    it('is named for every state', () => {
        expect(Object.keys(stateLabels)).toEqual(['open', 'preview', 'locked', 'exported', 'acknowledged']);
        expect(stateLabels.acknowledged).toBe('Diakui Finance');
    });

    it('says what happens next, and who does it', () => {
        expect(nextStep('open')).toContain('pratinjau');
        expect(nextStep('preview')).toContain('orang lain');
        expect(nextStep('locked')).toContain('Finance');
        expect(nextStep('acknowledged')).toContain('Selesai');
    });
});

describe('why a period cannot be locked', () => {
    it('is what is still unsettled', () => {
        expect(lockBlock(['Ada cuti belum diputuskan'], false)).toContain('1 hal');
    });

    it('is the one who composed it, when nothing is unsettled', () => {
        expect(lockBlock([], true)).toContain('disusun oleh Anda');
    });

    it('is nothing when someone else may lock it', () => {
        expect(lockBlock([], false)).toBeNull();
    });
});

describe('the lines of a period', () => {
    it('are named for every component the server sends', () => {
        expect(Object.keys(componentLabels)).toEqual([
            'base_pay',
            'unpaid_leave',
            'overtime',
            'reimbursement',
            'cash_advance',
            'ewa',
            'bpjs',
            'pph21',
            'thr',
            'employer_contribution',
            'tax_borne',
            'tax_allowance',
            'pph21_surcharge',
            'pph26',
            'loan_benefit',
        ]);
    });
});

describe('what is open against a period', () => {
    it('names a failed delivery apart from a total that differs', () => {
        expect(Object.keys(exceptionLabels)).toEqual([
            'deduction_failed',
            'ewa_deduction_failed',
            'export_mismatch',
            'delivery_failed',
        ]);
    });

    it('says taken by the receiver, which is not acknowledged by Finance', () => {
        expect(deliveryStateLabels.accepted).toBe('Diterima penerima');
        expect(deliveryStateLabels.accepted).not.toMatch(/diakui/i);
    });

    it('says a hand-over set aside by a person is discarded, and one called off is called off', () => {
        expect(deliveryStateLabels.discarded).toBe('Dibuang');
        expect(deliveryStateLabels.cancelled).toBe('Dibatalkan');
    });
});

describe('why settling an exception was refused', () => {
    it('shows the missing reason on the reason field, whichever name the server used', () => {
        expect(exceptionRefusal({ reason: 'Tulis alasannya.' }).reason).toBe('Tulis alasannya.');
        expect(exceptionRefusal({ note: 'Terlalu panjang.' }).reason).toBe('Terlalu panjang.');
    });

    it('shows a period that is not locked yet, which no field carries', () => {
        const refusal = exceptionRefusal({ period: 'Periode ini belum dikunci.' });
        expect(refusal.period).toBe('Periode ini belum dikunci.');
        expect(refusal.reason).toBeUndefined();
    });
});
