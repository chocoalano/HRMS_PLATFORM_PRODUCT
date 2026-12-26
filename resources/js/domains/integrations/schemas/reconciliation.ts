import type { ReconciliationKind, ReconciliationLimits, SubscriptionChoice } from '../types';

export type ReconciliationDraft = {
    kind: string;
    subscription: string;
    from: string;
    to: string;
    file: File | null;
};

type Field = 'subscription' | 'from' | 'to' | 'file';

/** What is wrong with the form of a reconciliation before a file leaves the browser. */
export function reconciliationProblems(
    draft: ReconciliationDraft,
    limits: ReconciliationLimits,
): Partial<Record<Field, string>> {
    const problems: Partial<Record<Field, string>> = {};
    if (draft.from === '') problems.from = 'Pilih tanggal awal.';
    if (draft.to === '') problems.to = 'Pilih tanggal akhir.';
    else if (draft.from !== '' && draft.to < draft.from)
        problems.to = 'Tanggal akhir tidak boleh sebelum tanggal awal.';
    if ((draft.kind as ReconciliationKind) !== 'list') return problems;

    if (draft.subscription === '') problems.subscription = 'Pilih langganan penerima.';
    if (draft.file === null) problems.file = 'Pilih berkas daftar ID.';
    else if (!/\.(csv|xlsx|xls)$/i.test(draft.file.name)) problems.file = 'Berkas harus .csv, .xlsx, atau .xls.';
    else if (draft.file.size > limits.max_bytes) {
        problems.file = `Berkas paling besar ${Math.round(limits.max_bytes / (1024 * 1024))} MB.`;
    }

    return problems;
}

/** The subscriptions a list can be checked against: the ones that are on. */
export function activeChoices(subscriptions: SubscriptionChoice[]): { value: string; label: string }[] {
    return subscriptions
        .filter((subscription) => subscription.active)
        .map((subscription) => ({ value: String(subscription.id), label: subscription.name }));
}

export type Group = { key: 'missing' | 'unknown' | 'matched'; count: number; note: string | null };

/** The three groups a list falls into, in the order a person acts on them. */
export function groupsOf(counts: { matched: number; missing: number; unknown: number; duplicates: number }): Group[] {
    return [
        { key: 'missing', count: counts.missing, note: null },
        { key: 'unknown', count: counts.unknown, note: null },
        {
            key: 'matched',
            count: counts.matched,
            note: counts.duplicates > 0 ? `${counts.duplicates} ID tercatat lebih dari sekali di daftar.` : null,
        },
    ];
}
