import { describe, expect, it } from 'vite-plus/test';

import { useTour, type TourStep } from './useTour';

const step = (target: string): TourStep => ({ target, title: target, text: `${target}.` });
const steps = [step('a'), step('hilang'), step('b')];
/** The page holds `a` and `b` only, as it would for someone who may not do the other thing. */
const find = (target: string) => (target === 'hilang' ? null : ({ id: target } as HTMLElement));
const tour = () => useTour('halaman', () => steps, find);

describe('page tour', () => {
    it('walks the steps that are on the page, forth and back, and ends after the last', () => {
        const run = tour();
        run.start();

        expect(run.current.value?.target).toBe('a');
        expect(run.total.value).toBe(2);
        run.back();
        expect(run.current.value?.target).toBe('a');
        run.next();
        expect(run.current.value?.target).toBe('b');
        run.back();
        expect(run.current.value?.target).toBe('a');
        run.next();
        run.next();
        expect(run.current.value).toBeNull();
    });

    it('is offered once, and can still be asked for again', () => {
        const run = tour();
        run.offer();
        expect(run.current.value?.target).toBe('a');

        run.close();
        run.offer();
        expect(run.current.value).toBeNull();

        run.start();
        expect(run.current.value?.target).toBe('a');
    });

    it('is no longer offered once switched off', () => {
        const run = tour();
        run.mute();
        run.offer();

        expect(run.current.value).toBeNull();
    });

    it('stays closed when nothing it points at is on the page', () => {
        const run = useTour('kosong', () => [step('hilang')], find);
        run.offer();

        expect(run.current.value).toBeNull();
    });
});
