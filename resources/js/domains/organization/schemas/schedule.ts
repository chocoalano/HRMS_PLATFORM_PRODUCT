/** The time an announcement goes out: chosen on the writer's own clock, sent as one instant. */
const pad = (value: number) => String(value).padStart(2, '0');

export function scheduledInstant(date: string, time: string): string {
    return date && time ? new Date(`${date}T${time}:00`).toISOString() : '';
}

export function localParts(instant: string | null): { date: string; time: string } {
    if (!instant) {
        return { date: '', time: '' };
    }
    const at = new Date(instant);

    return {
        date: `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}`,
        time: `${pad(at.getHours())}:${pad(at.getMinutes())}`,
    };
}

const halfHours = Array.from({ length: 48 }, (_, slot) => `${pad(Math.floor(slot / 2))}:${slot % 2 ? '30' : '00'}`);

/** Every half hour, and the time already chosen when it is none of those. */
export function timeChoices(chosen: string): { value: string; label: string }[] {
    const times = chosen && !halfHours.includes(chosen) ? [...halfHours, chosen].sort() : halfHours;

    return times.map((time) => ({ value: time, label: time }));
}
