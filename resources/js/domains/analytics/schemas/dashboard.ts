import { formatMonth, formatNumber, formatRupiah } from '@/shared/lib/format';
import type { CardBar, ComparisonBasis, Days, Group, Measure, TrendPoint, Unit } from '../types';
import { barGroupLabels, barLabels } from './labels';

/** A number with the unit it is a number of, as it is written: "5 orang", "36,4%", "Rp 1.250.000". */
export function formatAmount(value: number, unit: Unit): string {
    switch (unit) {
        case 'people':
            return `${formatNumber(value)} orang`;
        case 'percent':
            return `${formatNumber(value, { maximumFractionDigits: 1 })}%`;
        case 'hours':
            return `${formatNumber(value, { maximumFractionDigits: 2 })} jam`;
        case 'days':
            return `${formatNumber(value, { maximumFractionDigits: 1 })} hari`;
        case 'rupiah':
            return formatRupiah(value);
    }
}

/** The unit of the number a figure is headed by; none when it has no one number. */
export function unitOf(measure: Measure): Unit | null {
    if (measure.kind === 'number') return measure.unit;
    if (measure.kind === 'variance') return 'rupiah';

    return null;
}

/** The one number a trend and a comparison are made of. */
export function headline(measure: Measure): number | null {
    if (measure.kind === 'number') return measure.value;
    if (measure.kind === 'variance') return measure.change;

    return null;
}

/** What a figure says in words, for a card and for a table cell. */
export function measureText(measure: Measure): string {
    switch (measure.kind) {
        case 'number':
            return formatAmount(measure.value, measure.unit);
        case 'empty':
            return 'Belum ada data';
        case 'hidden':
            return `Kurang dari ${measure.below} orang`;
        case 'bars':
            return `${measure.bars.length} kelompok`;
        case 'variance':
            return measure.change === null ? 'Belum ada pembanding' : signed(measure.change, 'rupiah');
    }
}

function signed(value: number, unit: Unit): string {
    return `${value > 0 ? '+' : value < 0 ? '−' : ''}${formatAmount(Math.abs(value), unit)}`;
}

/** What a comparison is set against, in the words a card and the detail page share. */
export function basisText(basis: ComparisonBasis): string {
    return basis === 'last_full_month' ? 'bulan lalu (penuh)' : 'hari yang sama bulan lalu';
}

/** How a number moved, in words and not only in color: "Naik 1 orang (25%) dibanding hari yang sama bulan lalu (1 Nov 2026 sampai 14 Nov 2026)". */
export function changeText(
    change: { amount: number; percent: number | null },
    unit: Unit,
    earlier: { period: Days; basis: ComparisonBasis },
): string {
    const direction = change.amount > 0 ? 'Naik' : change.amount < 0 ? 'Turun' : 'Tidak berubah';
    const size = Math.abs(change.amount);
    const how =
        unit === 'percent'
            ? `${formatNumber(size, { maximumFractionDigits: 1 })} poin persentase`
            : formatAmount(size, unit);
    const share =
        unit !== 'percent' && change.percent !== null
            ? ` (${formatNumber(Math.abs(change.percent), { maximumFractionDigits: 1 })}%)`
            : '';

    return `${direction}${change.amount === 0 ? '' : ` ${how}${share}`} dibanding ${basisText(earlier.basis)} (${shortDate(earlier.period.from)} sampai ${shortDate(earlier.period.to)})`;
}

const months = ['Jan', 'Feb', 'Mar', 'Apr', 'Mei', 'Jun', 'Jul', 'Agu', 'Sep', 'Okt', 'Nov', 'Des'];

/** `2026-12` as "Des 2026". */
export function shortMonth(month: string): string {
    const [year, number] = month.split('-');
    const name = months[Number(number) - 1];

    return name ? `${name} ${year}` : month;
}

/** `2026-11-14` as "14 Nov 2026". */
export function shortDate(date: string): string {
    const [year, month, day] = date.split('-');
    const name = months[Number(month) - 1];

    return name ? `${Number(day)} ${name} ${year}` : date;
}

/** The days a figure was read over, such as "1 sampai 14 Des 2026". */
export function spanText(days: Days): string {
    return `${shortDate(days.from)} sampai ${shortDate(days.to)}`;
}

export type Dot = { x: number; y: number; month: string; value: number | null };

export type TrendShape = {
    /** Runs of consecutive months that have a number, as the points of a line. */
    lines: string[];
    dots: Dot[];
    low: number;
    high: number;
};

export type Frame = { width: number; height: number; left: number; right: number; top: number; bottom: number };

/** Where each month of a trend is drawn. A month without a number is a dot on the floor and breaks the line. */
export function trendShape(points: TrendPoint[], frame: Frame): TrendShape {
    const known = points.flatMap((point) => (point.value === null ? [] : [point.value]));
    let low = known.length ? Math.min(...known) : 0;
    let high = known.length ? Math.max(...known) : 1;
    if (low === high) {
        low -= 1;
        high += 1;
    }
    const across = frame.width - frame.left - frame.right;
    const down = frame.height - frame.top - frame.bottom;
    const dots = points.map((point, at): Dot => {
        const x = points.length > 1 ? frame.left + (at * across) / (points.length - 1) : frame.left + across / 2;
        const y =
            point.value === null
                ? frame.height - frame.bottom
                : frame.top + ((high - point.value) / (high - low)) * down;

        return { x: round(x), y: round(y), month: point.month, value: point.value };
    });
    const lines: string[] = [];
    let run: Dot[] = [];
    for (const dot of dots) {
        if (dot.value === null) {
            if (run.length > 1) lines.push(run.map((one) => `${one.x},${one.y}`).join(' '));
            run = [];
        } else {
            run.push(dot);
        }
    }
    if (run.length > 1) lines.push(run.map((one) => `${one.x},${one.y}`).join(' '));

    return { lines, dots, low, high };
}

const round = (value: number) => Math.round(value * 10) / 10;

/** One bar to draw: how long it is, as a share of the longest, and what is written beside it. */
export type ChartBar = {
    label: string;
    value: number | null;
    text: string;
    /** Too few people stand behind it, so it has a length of nothing and says why. */
    hidden: boolean;
    /** How many people the group has, or `<5`; only a breakdown by branch or department says it. */
    people?: string;
};

export function barShares(bars: ChartBar[]): number[] {
    const longest = Math.max(0, ...bars.map((bar) => bar.value ?? 0));

    return bars.map((bar) => (bar.value === null || longest === 0 ? 0 : Math.max(bar.value / longest, 0.02)));
}

/** The bars of a breakdown, one chart for each of its dimensions. */
export function barsOf(bars: CardBar[]): { group: string; title: string; bars: ChartBar[] }[] {
    const order: string[] = [];
    for (const bar of bars) if (!order.includes(bar.group)) order.push(bar.group);

    return order.map((group) => ({
        group,
        title: barGroupLabels[group] ?? group,
        bars: bars
            .filter((bar) => bar.group === group)
            .map((bar) => ({
                label: barLabels[group]?.[bar.key] ?? bar.key,
                value: bar.value,
                hidden: bar.value === null,
                text:
                    bar.value === null
                        ? `<${bar.below ?? ''} orang`
                        : `${formatNumber(bar.value)}${bar.rate === null ? '' : ` (${formatNumber(bar.rate, { maximumFractionDigits: 1 })}%)`}`,
            })),
    }));
}

/** The groups of a breakdown by branch or department: the figure of each, or that its people are too few. */
export function groupBars(groups: Group[]): ChartBar[] {
    return groups.map((group) => {
        const value = group.value ? headline(group.value) : null;

        return {
            label: group.label,
            value,
            hidden: group.value === null,
            people: String(group.people),
            text: group.value === null ? 'Disembunyikan' : measureText(group.value),
        };
    });
}

/** The rows a trend is written as in a table. */
export function trendRows(points: TrendPoint[], unit: Unit): string[][] {
    return points.map((point) => [
        formatMonth(point.month),
        point.value === null ? 'Tidak tersedia' : formatAmount(point.value, unit),
    ]);
}

/** What a chart is for people who cannot see it: the first and the last number and the range between. */
export function describeTrend(points: TrendPoint[], unit: Unit): string {
    const known = points.filter((point): point is TrendPoint & { value: number } => point.value !== null);
    if (known.length === 0) return 'Tidak ada angka dalam dua belas bulan terakhir.';
    const first = known[0]!;
    const last = known[known.length - 1]!;
    const low = Math.min(...known.map((point) => point.value));
    const high = Math.max(...known.map((point) => point.value));

    return `Tren ${points.length} bulan, dari ${formatAmount(first.value, unit)} pada ${shortMonth(first.month)} ke ${formatAmount(last.value, unit)} pada ${shortMonth(last.month)}; terendah ${formatAmount(low, unit)}, tertinggi ${formatAmount(high, unit)}.`;
}

/** Where a metric stands in the tenant, in words. A certification of an older version counts for nothing, and says so. */
export function standingText(row: {
    standing: 'official' | 'unofficial' | 'hidden';
    state: string;
    certified_version: number | null;
    class: string;
    version?: number;
}): string {
    if (row.standing === 'official') {
        return row.certified_version === null ? 'Tersertifikasi' : `Tersertifikasi (v${row.certified_version})`;
    }
    if (row.state === 'retired') return 'Dipensiunkan: tidak tampil';
    const older =
        row.certified_version !== null && row.version !== undefined && row.certified_version !== row.version
            ? `Belum tersertifikasi pada versi ${row.version} (v${row.certified_version} sudah disertifikasi)`
            : null;
    if (row.standing === 'unofficial') {
        return older
            ? `${older}: tampil dengan label, perlu disahkan ulang`
            : 'Belum tersertifikasi: tampil dengan label';
    }

    return older
        ? `${older}: tidak tampil sebagai angka, perlu disahkan ulang`
        : 'Belum tersertifikasi: tidak tampil sebagai angka';
}

/** Whether certifying this metric asks what the figure was checked against. */
export function needsNote(metricClass: string): boolean {
    return metricClass === 'payroll' || metricClass === 'legal';
}

/** The note of a certification, or why it cannot be sent. */
export function noteProblem(note: string, metricClass: string): string | null {
    const text = note.trim();
    if (needsNote(metricClass) && text === '') return 'Isi catatan validasi: angka ini dicocokkan dengan apa.';
    if (Array.from(text).length > 500) return 'Catatan validasi paling banyak 500 karakter.';

    return null;
}
