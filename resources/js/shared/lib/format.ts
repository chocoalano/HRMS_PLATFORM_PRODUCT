/** Numbers and dates as Indonesians write them. */
const dates = new Intl.DateTimeFormat('id-ID', { dateStyle: 'long', timeZone: 'UTC' });

/**
 * The company's own time zone, which every moment and every "today" on a page is read by, not the
 * browser's. The server sends it as `auth.time_zone` and the layout keeps it here; until it does,
 * this is the product's zone. A day (`YYYY-MM-DD`) has no zone and is never moved by it.
 */
export const DEFAULT_TIME_ZONE = 'Asia/Jakarta';
let zone = DEFAULT_TIME_ZONE;

export function setTimeZone(name: string | undefined | null): void {
    if (name && name !== zone && isZone(name)) {
        zone = name;
    }
}

export function timeZone(): string {
    return zone;
}

function isZone(name: string): boolean {
    try {
        new Intl.DateTimeFormat('id-ID', { timeZone: name });

        return true;
    } catch {
        return false;
    }
}

const zoned = new Map<string, Intl.DateTimeFormat>();

/** One formatter per zone and shape: building them is the slow part. */
function zoneFormat(name: string, options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
    const key = `${name}|${JSON.stringify(options)}`;
    let found = zoned.get(key);
    if (!found) {
        found = new Intl.DateTimeFormat('id-ID', { ...options, timeZone: name });
        zoned.set(key, found);
    }

    return found;
}

/** What the clocks in the zone say at this instant, as numbers. */
export function zonedParts(at: Date, name = zone) {
    const found = Object.fromEntries(
        zoneFormat(name, {
            year: 'numeric',
            month: 'numeric',
            day: 'numeric',
            hour: 'numeric',
            minute: 'numeric',
            second: 'numeric',
            hourCycle: 'h23',
        })
            .formatToParts(at)
            .map((part) => [part.type, part.value]),
    );

    return {
        year: Number(found.year),
        month: Number(found.month),
        day: Number(found.day),
        hour: Number(found.hour),
        minute: Number(found.minute),
        second: Number(found.second),
    };
}

const two = (value: number) => String(value).padStart(2, '0');

/** The company's calendar day at this instant, as `YYYY-MM-DD`: today, by default. */
export function todayInZone(at = new Date(), name = zone): string {
    const { year, month, day } = zonedParts(at, name);

    return `${year}-${two(month)}-${two(day)}`;
}

/** The moment the clocks in the zone show this date and time (`HH:MM`). */
export function instantInZone(date: string, time: string, name = zone): Date {
    const [year, month, day] = date.split('-').map(Number);
    const [hour, minute] = time.split(':').map(Number);
    const wanted = Date.UTC(year, month - 1, day, hour, minute);
    const offsetAt = (instant: number) => {
        const shown = zonedParts(new Date(instant), name);

        return Date.UTC(shown.year, shown.month - 1, shown.day, shown.hour, shown.minute, shown.second) - instant;
    };
    // The offset of the guess, then of the answer, which settles it except inside a clock change.
    const first = wanted - offsetAt(wanted);

    return new Date(wanted - offsetAt(first));
}

/** How a time there is marked: WIB, WITA or WIT for Indonesia, and the offset for any other. */
export function zoneAbbreviation(at: Date, name = zone): string {
    const indonesian: Record<string, string> = {
        'Asia/Jakarta': 'WIB',
        'Asia/Pontianak': 'WIB',
        'Asia/Makassar': 'WITA',
        'Asia/Jayapura': 'WIT',
    };

    return (
        indonesian[name] ??
        zoneFormat(name, { timeZoneName: 'shortOffset' })
            .formatToParts(at)
            .find((part) => part.type === 'timeZoneName')
            ?.value.replace('GMT', 'UTC')
            .replace('.', ':') ??
        name
    );
}

export function formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
    return new Intl.NumberFormat('id-ID', options).format(value);
}

/** Thousands dotted as the app shows them: "1.500", "1.500.000,25". */
const dotted = /^[1-9]\d{0,2}(\.\d{3})+(,\d+)?$/;

/**
 * A number as a person typed it, written as the server reads it: "1.500,25" is "1500.25" and "1,5" is "1.5".
 * A dot before groups of three digits separates thousands; any other single dot is a decimal mark. `null`
 * when it is no number.
 */
export function typedNumber(typed: string): string | null {
    const text = typed.trim();
    if (dotted.test(text)) return text.replaceAll('.', '').replace(',', '.');

    return /^\d+([.,]\d+)?$/.test(text) ? text.replace(',', '.') : null;
}

/** A sum typed with or without "Rp" and thousands dots, as digits. What is none goes as typed, to be refused. */
export function typedRupiah(typed: string): string {
    const amount = typed.replace(/rp|\s/gi, '');

    return /^\d+$/.test(amount) || (dotted.test(amount) && !amount.includes(',')) ? amount.replaceAll('.', '') : typed;
}

/** Whole rupiah, such as "Rp 1.250.000". */
export function formatRupiah(amount: number): string {
    return formatNumber(amount, { style: 'currency', currency: 'IDR', maximumFractionDigits: 0 });
}

/** A `YYYY-MM-DD` date, such as "17 Agustus 1990". Read as UTC so no time zone shifts the day. */
export function formatDate(date: string): string {
    const parsed = new Date(`${date}T00:00:00Z`);

    return Number.isNaN(parsed.getTime()) ? date : dates.format(parsed);
}

/** An instant as the company's clock has it, with the zone named: "10 Des 2026, 07.30 WIB". */
export function formatDateTime(instant: string): string {
    const parsed = new Date(instant);
    if (Number.isNaN(parsed.getTime())) {
        return instant;
    }

    return `${zoneFormat(zone, { dateStyle: 'medium', timeStyle: 'short' }).format(parsed)} ${zoneAbbreviation(parsed)}`;
}

/** The company's day of a moment, written as a date. The text of a moment begins with its UTC day. */
export function formatDayOf(instant: string): string {
    return formatDate(todayInZone(new Date(instant)));
}

/** A `YYYY-MM-DD` date moved by whole days. */
export function addDays(date: string, days: number): string {
    const moved = new Date(`${date}T00:00:00Z`);
    moved.setUTCDate(moved.getUTCDate() + days);

    return moved.toISOString().slice(0, 10);
}

const shortDays = new Intl.DateTimeFormat('id-ID', {
    weekday: 'short',
    day: 'numeric',
    month: 'short',
    timeZone: 'UTC',
});

/** A date as a column heading, such as "Sen, 14 Des". */
export function formatDay(date: string): string {
    const parsed = new Date(`${date}T00:00:00Z`);

    return Number.isNaN(parsed.getTime()) ? date : shortDays.format(parsed);
}

const monthNames = new Intl.DateTimeFormat('id-ID', { month: 'long', year: 'numeric', timeZone: 'UTC' });

/** A `YYYY-MM` month, such as "Desember 2026". */
export function formatMonth(month: string): string {
    const parsed = new Date(`${month}-01T00:00:00Z`);

    return Number.isNaN(parsed.getTime()) ? month : monthNames.format(parsed);
}

/** The last twelve months to choose from, and the one on screen if it is older. */
export function monthChoices(selected: string, now = new Date()): { value: string; label: string }[] {
    const { year, month: current } = zonedParts(now);
    const months = Array.from({ length: 12 }, (_, back) =>
        new Date(Date.UTC(year, current - 1 - back, 1)).toISOString().slice(0, 7),
    );

    return (months.includes(selected) ? months : [...months, selected]).map((value) => ({
        value,
        label: formatMonth(value),
    }));
}
