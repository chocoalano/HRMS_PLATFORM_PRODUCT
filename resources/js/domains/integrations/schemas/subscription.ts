import type { CatalogEvent, EventClass, SecretMode, SecretRules } from '../types';

/** What is sent as the secret: the secret as it was typed, or a reference to a variable of the process. */
export function secretValue(mode: SecretMode, text: string): string {
    const typed = text.trim();

    return mode === 'env' ? `env:${typed}` : typed;
}

/** Why the secret cannot be sent, as the server will judge it; `null` when it can. */
export function secretProblem(mode: SecretMode, text: string, rules: SecretRules): string | null {
    const typed = text.trim();
    if (mode === 'sealed') {
        if (typed === '') return 'Isi rahasianya.';
        if (typed.length < rules.min_length) return `Rahasia paling sedikit ${rules.min_length} karakter.`;
        if (typed.length > rules.max_length) return `Rahasia paling banyak ${rules.max_length} karakter.`;

        return null;
    }
    if (typed === '') return 'Isi nama variabelnya.';
    if (!typed.startsWith(rules.env_prefix)) return `Nama variabel harus berawalan ${rules.env_prefix}.`;
    const rest = typed.slice(rules.env_prefix.length);
    if (rest === '') return `Tambahkan nama setelah awalan ${rules.env_prefix}.`;
    if (!/^[A-Z0-9_]+$/.test(rest)) return 'Pakai huruf besar, angka, dan garis bawah saja.';

    return null;
}

/**
 * The same matching the server does: every event, one by name, or the actions of one domain. An event that
 * a newer version replaces (`superseded`) is left out of the first two: only its own name asks for it.
 */
export function matchesPattern(pattern: string, name: string, superseded = false): boolean {
    if (pattern === '*') return !superseded;
    if (pattern.endsWith('.*')) {
        const stem = pattern.slice(0, -2);
        if (superseded || !name.startsWith(`${stem}.`) || !/\.v\d+$/.test(name)) return false;

        return name.slice(stem.length + 1).split('.').length === 2;
    }

    return pattern === name;
}

/** A pattern for each domain the catalog has events of. */
export function patternChoices(events: CatalogEvent[]): { pattern: string; domain: string; count: number }[] {
    const domains = new Map<string, number>();
    for (const event of events) {
        if (event.deprecated) continue;
        const domain = event.name.split('.')[1];
        if (domain) domains.set(domain, (domains.get(domain) ?? 0) + 1);
    }

    return [...domains]
        .sort(([one], [other]) => one.localeCompare(other))
        .map(([domain, count]) => ({ pattern: `hrms.${domain}.*`, domain, count }));
}

/** The classes of data that the patterns would send away, so that a person is told before they save. */
export function classesOf(patterns: string[], events: CatalogEvent[]): EventClass[] {
    const classes = new Set<EventClass>();
    for (const event of events) {
        if (patterns.some((pattern) => matchesPattern(pattern, event.name, event.deprecated !== null))) {
            classes.add(event.class);
        }
    }

    return [...classes].sort();
}

export type SubscriptionDraft = { name: string; url: string; patterns: string[]; confirmed: boolean };

/** What is wrong with a subscription before it is sent, beside the field it is wrong in. */
export function subscriptionProblems(
    draft: SubscriptionDraft,
    rules: SecretRules,
): Partial<Record<'name' | 'url' | 'patterns' | 'everything', string>> {
    const problems: Partial<Record<'name' | 'url' | 'patterns' | 'everything', string>> = {};
    if (draft.name.trim() === '') problems.name = 'Isi nama langganan.';
    if (draft.url.trim() === '') problems.url = 'Isi alamat penerima.';
    if (draft.patterns.length === 0) problems.patterns = 'Pilih paling sedikit satu pola event.';
    else if (draft.patterns.length > rules.max_patterns)
        problems.patterns = `Paling banyak ${rules.max_patterns} pola.`;
    if (draft.patterns.includes('*') && !draft.confirmed) {
        problems.everything = 'Setujui dulu bahwa semua event, termasuk data pribadi dan keuangan, boleh dikirim.';
    }

    return problems;
}
