import type { DeadLetterItem } from '../types';

/** What the server writes where a value may not be shown. */
export const HIDDEN = '[disembunyikan]';

export type ContentRow = { key: string; text: string; hidden: boolean };

/** The keys of a masked content and what each says; none when the whole of it was withheld. */
export function contentRows(content: DeadLetterItem['content']): ContentRow[] {
    if (typeof content !== 'object' || content === null || Array.isArray(content)) return [];

    return Object.entries(content).map(([key, value]) => ({
        key,
        hidden: value === HIDDEN,
        text: Array.isArray(value) ? value.join(', ') : value === null ? '-' : String(value),
    }));
}
