import { instantInZone, zonedParts } from '@/shared/lib/format';

/** The time an announcement goes out: chosen on the company's clock, sent as one instant. */
const pad = (value: number) => String(value).padStart(2, '0');

export function scheduledInstant(date: string, time: string): string {
    return date && time ? instantInZone(date, time).toISOString() : '';
}

export function localParts(instant: string | null): { date: string; time: string } {
    if (!instant) {
        return { date: '', time: '' };
    }
    const at = zonedParts(new Date(instant));

    return {
        date: `${at.year}-${pad(at.month)}-${pad(at.day)}`,
        time: `${pad(at.hour)}:${pad(at.minute)}`,
    };
}

const halfHours = Array.from({ length: 48 }, (_, slot) => `${pad(Math.floor(slot / 2))}:${slot % 2 ? '30' : '00'}`);

/** Every half hour, and the time already chosen when it is none of those. */
export function timeChoices(chosen: string): { value: string; label: string }[] {
    const times = chosen && !halfHours.includes(chosen) ? [...halfHours, chosen].sort() : halfHours;

    return times.map((time) => ({ value: time, label: time }));
}
