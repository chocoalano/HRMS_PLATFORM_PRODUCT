import type {
    Aggregation,
    Classification,
    Dataset,
    Export,
    OfferedField,
    Operand,
    Reach,
    ReportFilter,
    ReportSpec,
} from '../types';
import { formatDate, formatNumber, formatRupiah } from '@/shared/lib/format';
import { fieldLabel as fieldName } from './labels';

const rank: Record<Classification, number> = { internal: 0, confidential: 1, sensitive: 2 };

/** The most sensitive of the classes; a report that touches nothing is the lowest. */
export function highest(classes: Classification[]): Classification {
    return classes.reduce<Classification>((top, one) => (rank[one] > rank[top] ? one : top), 'internal');
}

/** A spec that is empty, of the dataset. */
export function blankSpec(dataset: string): ReportSpec {
    return { dataset, fields: [], filters: [], group_by: [], aggregates: [], order_by: [], retain_days: null };
}

/** The fields a dataset offers, by name. */
function offered(datasets: Dataset[], key: string): Map<string, OfferedField> {
    return new Map((datasets.find((dataset) => dataset.key === key)?.fields ?? []).map((field) => [field.name, field]));
}

/** The columns a report makes, in order: the fields, or the groups and then what is added up. */
export function columnsOf(spec: ReportSpec): string[] {
    if (spec.group_by.length || spec.aggregates.length) {
        return [...spec.group_by, ...spec.aggregates.map(columnOfAggregate)];
    }

    return [...spec.fields];
}

export function columnOfAggregate(aggregate: Aggregation): string {
    return aggregate.field ? `${aggregate.function}_${aggregate.field}` : aggregate.function;
}

/**
 * What of a spec the dataset still offers. A report saved when a field was on the list is not made to
 * name it again: it is dropped, and the names are given back to say so.
 */
export function sanitize(spec: ReportSpec, datasets: Dataset[]): { spec: ReportSpec; dropped: string[] } {
    const known = offered(datasets, spec.dataset);
    const dropped: string[] = [];
    if (known.size === 0 && !datasets.some((dataset) => dataset.key === spec.dataset)) {
        dropped.push(spec.dataset);
    }
    const keep = (name: string) => {
        if (known.has(name)) return true;
        dropped.push(name);

        return false;
    };
    const kept: ReportSpec = {
        ...spec,
        fields: spec.fields.filter(keep),
        group_by: spec.group_by.filter(keep),
        filters: spec.filters.filter((filter) => keep(filter.field)),
        aggregates: spec.aggregates.filter((aggregate) => !aggregate.field || keep(aggregate.field)),
        order_by: [],
    };
    const columns = columnsOf(kept);
    kept.order_by = spec.order_by.filter((order) => columns.includes(order.field));

    return { spec: kept, dropped: [...new Set(dropped)] };
}

/** How sensitive a report is: the most sensitive field it selects, groups, adds up, or filters by. */
export function classOfSpec(spec: ReportSpec, datasets: Dataset[]): Classification {
    const known = offered(datasets, spec.dataset);
    const touched = [
        ...spec.fields,
        ...spec.group_by,
        ...spec.aggregates.flatMap((aggregate) => (aggregate.field ? [aggregate.field] : [])),
        ...spec.filters.map((filter) => filter.field),
    ];

    return highest(touched.flatMap((name) => known.get(name)?.class ?? []));
}

const branchValues = (filter: ReportFilter): number[] => {
    const operands: Operand[] =
        filter.op === 'is' ? [filter.value] : filter.op === 'in' ? filter.values : [filter.from, filter.to];

    return operands.flatMap((operand) => (operand.type === 'int' ? [operand.value] : []));
};

/**
 * The filters, by position, that name a branch a person's view does not reach. Such a filter does not
 * widen the view: its result is empty, and the person is told why instead of being shown nothing.
 */
export function outOfScope(filters: ReportFilter[], reach: Reach): number[] {
    if (reach.audience !== 'branches') return [];

    return filters.flatMap((filter, at) =>
        filter.field === 'branch_id' &&
        filter.op !== 'between' &&
        branchValues(filter).some((id) => !reach.branches.includes(id))
            ? [at]
            : [],
    );
}

/** What asking for the file of a run of this class takes. */
export function exportRule(
    reportClass: Classification,
    confidentialNeedsApproval: boolean,
): { purpose: boolean; approval: boolean; text: string } {
    const approval = reportClass === 'sensitive' || (reportClass === 'confidential' && confidentialNeedsApproval);
    const purpose = reportClass !== 'internal';
    const text = !purpose
        ? 'Berkas ini hanya memuat angka agregat. Tidak perlu tujuan atau persetujuan, tetapi pengunduhannya tetap dicatat.'
        : approval
          ? 'Berkas ini harus disetujui orang lain sebelum bisa diunduh, dan tujuan wajib diisi. Persetujuan berlaku 24 jam dan berkasnya bisa diunduh satu kali.'
          : 'Tujuan wajib diisi. Berkas bisa diunduh satu kali dalam 24 jam setelah diajukan.';

    return { purpose, approval, text };
}

/** Whether the file can still be taken: approved, not used, and not past its time as the clock says now. */
export function canDownload(grant: Export, now: number): boolean {
    if (grant.status !== 'approved' || grant.downloads_left < 1 || !grant.expires_at) return false;
    const until = Date.parse(grant.expires_at);

    return !Number.isNaN(until) && until >= now;
}

/** Whether a run is still waiting to be done. */
export const isWorking = (status: string): boolean => status === 'queued' || status === 'running';

export function operandText(operand: Operand): string {
    switch (operand.type) {
        case 'date':
            return formatDate(operand.value);
        case 'money':
            return formatRupiah(operand.value);
        case 'bool':
            return operand.value ? 'ya' : 'tidak';
        case 'int':
            return formatNumber(operand.value);
        default:
            return operand.value;
    }
}

/** A cell of a result as a person reads it. */
export function cellText(
    value: string | number | boolean | null,
    column: string,
    kinds: Record<string, string>,
): string {
    if (value === null || value === undefined) return '-';
    if (typeof value === 'boolean') return value ? 'ya' : 'tidak';
    if (typeof value === 'number') return kinds[column] === 'money' ? formatRupiah(value) : formatNumber(value);

    return /^\d{4}-\d{2}-\d{2}$/.test(value) && kinds[column] === 'date' ? formatDate(value) : value;
}

/** The kind of each column a report makes, where the dataset says it. */
export function kindsOfColumns(spec: ReportSpec, datasets: Dataset[]): Record<string, string> {
    const known = offered(datasets, spec.dataset);
    const kinds: Record<string, string> = {};
    for (const name of [...spec.fields, ...spec.group_by]) kinds[name] = known.get(name)?.kind ?? 'text';
    for (const aggregate of spec.aggregates) {
        const kind = aggregate.field ? known.get(aggregate.field)?.kind : 'int';
        kinds[columnOfAggregate(aggregate)] = aggregate.function === 'count' ? 'int' : (kind ?? 'int');
    }

    return kinds;
}

/** What a filter on a field of this kind may say: `between` only where there is an order. */
export function operatorsFor(kind: OfferedField['kind']): { value: ReportFilter['op']; label: string }[] {
    const ordered = kind === 'int' || kind === 'money' || kind === 'date';

    return [
        { value: 'is' as const, label: 'Sama dengan' },
        ...(kind === 'bool' ? [] : [{ value: 'in' as const, label: 'Salah satu dari' }]),
        ...(ordered ? [{ value: 'between' as const, label: 'Antara' }] : []),
    ];
}

/** A value as the person typed it, with its kind said out loud; `null` when it is no value of that kind. */
export function operandOf(kind: OfferedField['kind'], typed: string): Operand | null {
    const text = typed.trim();
    if (kind === 'bool') return text === 'true' || text === 'false' ? { type: 'bool', value: text === 'true' } : null;
    if (text === '') return null;
    if (kind === 'int' || kind === 'money') {
        const number = Number(text);

        return Number.isInteger(number) ? { type: kind, value: number } : null;
    }

    return kind === 'date'
        ? /^\d{4}-\d{2}-\d{2}$/.test(text)
            ? { type: 'date', value: text }
            : null
        : { type: 'text', value: text };
}

/** A value as it is typed again. */
export function typedOperand(operand: Operand | undefined): string {
    return operand === undefined ? '' : String(operand.value);
}

/** An empty filter on a field. */
export function blankFilter(field: OfferedField): ReportFilter {
    const empty: Operand =
        field.kind === 'bool'
            ? { type: 'bool', value: true }
            : field.kind === 'text'
              ? { type: 'text', value: '' }
              : field.kind === 'date'
                ? { type: 'date', value: '' }
                : { type: field.kind, value: 0 };

    return { op: 'is', field: field.name, value: empty };
}

function firstOperand(filter: ReportFilter, field: OfferedField): Operand {
    if (filter.op === 'is') return filter.value;
    if (filter.op === 'between') return filter.from;

    return filter.values[0] ?? (blankFilter(field) as Extract<ReportFilter, { op: 'is' }>).value;
}

/** The filter changed to say another thing of the same field, keeping what can be kept. */
export function withOperator(filter: ReportFilter, op: ReportFilter['op'], field: OfferedField): ReportFilter {
    if (filter.op === op) return filter;
    const first = firstOperand(filter, field);
    if (op === 'is') return { op, field: filter.field, value: first };
    if (op === 'in') return { op, field: filter.field, values: [first] };

    return { op, field: filter.field, from: first, to: first };
}

/** A filter said in words, for a report that is read and not edited. */
export function filterText(filter: ReportFilter): string {
    const field = fieldName(filter.field);
    if (filter.op === 'is') return `${field} = ${operandText(filter.value)}`;
    if (filter.op === 'in') return `${field} salah satu dari ${filter.values.map(operandText).join(', ')}`;

    return `${field} antara ${operandText(filter.from)} dan ${operandText(filter.to)}`;
}

/** Where a grant stands as the clock says now: one approved and past its time is over, whatever the page said. */
export function standing(grant: Export, now: number): Export['status'] {
    if (grant.status !== 'approved') return grant.status;
    const until = grant.expires_at ? Date.parse(grant.expires_at) : Number.NaN;

    return Number.isNaN(until) || until < now ? 'expired' : 'approved';
}
