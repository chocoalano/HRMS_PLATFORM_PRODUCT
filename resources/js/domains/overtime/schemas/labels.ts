import { formatNumber } from '@/shared/lib/format';
import type { OvertimeLine } from '../types';

export const flagLabels: Record<NonNullable<OvertimeLine['flag']>, string> = {
    no_clock_out: 'Tanpa absen pulang',
    no_attendance: 'Tanpa absen',
};

export const dayLabels: Record<NonNullable<OvertimeLine['day']>, string> = {
    workday: 'Hari kerja',
    rest_five: 'Hari libur',
    rest_six: 'Hari libur',
    short_holiday: 'Libur di hari terpendek',
};

export function hours(minutes: number): string {
    return `${formatNumber(minutes / 60, { maximumFractionDigits: 2 })} jam`;
}

/** What an approved and worked request comes to. */
export function worth(line: OvertimeLine): string | null {
    if (line.paid_minutes === null || line.multiplied_hours === null || line.day === null) return null;
    const multiplied = formatNumber(line.multiplied_hours, { maximumFractionDigits: 2 });

    return `${dayLabels[line.day]}: dibayar ${hours(line.paid_minutes)}, setara ${multiplied} jam upah`;
}
