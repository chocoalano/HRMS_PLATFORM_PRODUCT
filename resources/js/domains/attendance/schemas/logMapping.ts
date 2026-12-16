import type { LogMapping } from '../types';

/** What someone picks on screen. A column is its place as a string, or empty for none. */
export type ColumnChoices = {
    header_row: boolean;
    pin: string;
    date: string;
    clock: string;
    order: LogMapping['time']['order'];
    zone: string;
    status: string;
    arriving: string;
    leaving: string;
    auto: boolean;
};

export const emptyChoices = (): ColumnChoices => ({
    header_row: true,
    pin: '',
    date: '',
    clock: '',
    order: 'dmy',
    zone: '',
    status: '',
    arriving: '',
    leaving: '',
    auto: false,
});

export const dateOrderLabels: Record<ColumnChoices['order'], string> = {
    dmy: 'Tanggal/Bulan/Tahun (31/12/2026)',
    ymd: 'Tahun-Bulan-Tanggal (2026-12-31)',
    mdy: 'Bulan/Tanggal/Tahun (12/31/2026)',
};

/** First guesses from the names over the columns, to save picking the obvious ones. */
export function guessChoices(rows: string[][]): ColumnChoices {
    const names = rows[0] ?? [];
    const find = (wanted: RegExp, taken: string[] = []) => {
        const at = names.findIndex((name, index) => wanted.test(name) && !taken.includes(String(index)));

        return at < 0 ? '' : String(at);
    };
    const pin = find(/\b(pin|id|nik|no\.? ?id|user ?id|enroll)/i);
    const date = find(/tanggal|date|waktu|time/i, [pin]);
    const clock = find(/^(jam|time|pukul)$/i, [pin, date]);
    const status = find(/status|state|keterangan|in\/out/i, [pin, date, clock]);

    return { ...emptyChoices(), pin, date, clock, status };
}

const words = (text: string) =>
    text
        .split(',')
        .map((word) => word.trim())
        .filter((word) => word !== '');

/**
 * The mapping the server reads by. A column is kept by the name over it where that name is its own,
 * so that a saved profile still fits when the machine moves its columns about.
 */
export function mappingFrom(choices: ColumnChoices, rows: string[][]): LogMapping {
    const names = choices.header_row ? (rows[0] ?? []) : [];
    const column = (choice: string) => {
        const at = Number(choice);
        const name = names[at];

        return name && names.filter((other) => other.toLowerCase() === name.toLowerCase()).length === 1 ? name : at;
    };

    return {
        header_row: choices.header_row,
        pin: column(choices.pin),
        time: {
            date: column(choices.date),
            clock: choices.clock === '' ? null : column(choices.clock),
            order: choices.order,
        },
        zone: choices.zone === '' ? null : (choices.zone as LogMapping['zone']),
        status:
            choices.status === ''
                ? null
                : { column: column(choices.status), in: words(choices.arriving), out: words(choices.leaving) },
        direction: choices.auto ? 'auto' : 'column',
    };
}
