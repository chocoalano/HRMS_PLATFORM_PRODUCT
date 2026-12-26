/** What the form of an incident and of a target ask before they are sent. */
import { describe, expect, it } from 'vite-plus/test';

import type { Incident } from '../types';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

import { availableSteps, minutesProblem, noteProblem, openProblems, severityGuide } from './incident';
import { severityChoices, severityMeanings } from './labels';

const incident = (status: Incident['status']): Pick<Incident, 'status'> => ({ status });

describe('what can be done with an incident', () => {
    it('is to take it up, hold the trouble back, or close it, as far as it has got', () => {
        expect(availableSteps(incident('open'))).toEqual(['acknowledge', 'mitigate', 'resolve']);
        expect(availableSteps(incident('acknowledged'))).toEqual(['mitigate', 'resolve']);
        expect(availableSteps(incident('mitigated'))).toEqual(['resolve']);
        expect(availableSteps(incident('resolved'))).toEqual([]);
    });
});

describe('the note of a step', () => {
    it('is not left out, and is not longer than the server keeps', () => {
        expect(noteProblem('  ')).toBe('Isi catatannya.');
        expect(noteProblem('x'.repeat(501))).toBe('Catatan paling banyak 500 karakter.');
        expect(noteProblem('Penerima dipulihkan')).toBeNull();
    });
});

describe('an incident that is opened', () => {
    it('needs a title of at most 200 characters', () => {
        expect(openProblems({ title: ' ', reference_kind: '', reference_id: '' }).title).toBe('Isi judul insiden.');
        expect(openProblems({ title: 'x'.repeat(201), reference_kind: '', reference_id: '' }).title).toBe(
            'Judul paling banyak 200 karakter.',
        );
        expect(openProblems({ title: 'Webhook gudang gagal', reference_kind: '', reference_id: '' })).toEqual({});
    });

    it('needs the number of what it points at when it points at something, and not the other way round', () => {
        expect(openProblems({ title: 'a', reference_kind: 'run', reference_id: '' }).reference_id).toBe(
            'Isi nomor rujukannya.',
        );
        expect(openProblems({ title: 'a', reference_kind: '', reference_id: '9' }).reference_kind).toBe(
            'Pilih jenis rujukannya.',
        );
    });
});

describe('a target of a service level', () => {
    it('is empty, or a whole number of minutes up to a year', () => {
        expect(minutesProblem('')).toBeNull();
        expect(minutesProblem('30')).toBeNull();
        expect(minutesProblem('0')).toBe('Isi menit antara 1 dan 525.600, atau kosongkan.');
        expect(minutesProblem('1.5')).toBe('Isi menit antara 1 dan 525.600, atau kosongkan.');
        expect(minutesProblem('525601')).toBe('Isi menit antara 1 dan 525.600, atau kosongkan.');
    });
});

describe('what each severity means', () => {
    it('is said once, in four sentences, whatever the page or the form', () => {
        expect(severityMeanings).toEqual({
            S1: 'Layanan mati total',
            S2: 'Fungsi utama terganggu',
            S3: 'Sebagian fungsi terganggu',
            S4: 'Gangguan kecil',
        });
    });

    it('is where the choice of the form takes its words from', () => {
        expect(severityChoices.map((choice) => choice.value)).toEqual(['S1', 'S2', 'S3', 'S4']);
        for (const choice of severityChoices) {
            expect(choice.label).toBe(`${choice.value}: ${severityMeanings[choice.value]}`);
        }
    });

    it("has no number of minutes or hours in it: those are the client's to agree", () => {
        for (const meaning of Object.values(severityMeanings)) {
            expect(meaning).not.toMatch(/\d/);
        }
    });
});

describe('the guide of the incidents page', () => {
    const source = readFileSync(resolve(__dirname, '../pages/integrations/Incidents.vue'), 'utf8');
    const written = [...source.matchAll(/(?:text|title): '([^']*)'|^\s+'([^']*)',$/gm)]
        .map((one) => one[1] ?? one[2])
        .join(' ');
    const said = `${severityGuide} ${written}`;

    it('tells the four meanings, in the words of the one table', () => {
        for (const meaning of Object.values(severityMeanings)) {
            expect(severityGuide).toContain(meaning.toLowerCase());
        }
        for (const severity of Object.keys(severityMeanings)) {
            expect(severityGuide).toContain(severity);
        }
        expect(source).toContain('severityGuide,');
    });

    it('promises no time: no minutes and no hours, as no target is agreed', () => {
        expect(written.length).toBeGreaterThan(200);
        expect(said).not.toMatch(/\d+\s*(menit|jam|detik|hari)/i);
        expect(said).toContain('Target SLA');
    });

    it('still points the tour at the three parts of the page', () => {
        expect([...source.matchAll(/target: '([a-z-]+)'/g)].map((one) => one[1])).toEqual(['buka', 'insiden', 'sla']);
    });
});
