import { useForm } from '@inertiajs/vue3';
import { reactive, ref } from 'vue';

import { statutoryRoutes } from '../api/routes';
import { contributionLabels } from '../schemas/labels';
import type { ContributionKind, Holiday, StatutorySettings, TaxEmployee } from '../types';

/** One plain rate, from a day. */
export function useRate(tenant: string) {
    const form = useForm({
        tenant,
        kind: 'health_employee',
        code: '-',
        effective_from: '',
        value: '',
        source: '',
        note: '',
        verified: false,
    });

    function add() {
        form.post(statutoryRoutes.rates, {
            preserveScroll: true,
            onSuccess: () => form.reset('value', 'note'),
        });
    }

    return { form, add };
}

/** A table of rates, one row to a line. */
export function useRateTable(tenant: string) {
    const form = useForm({
        tenant,
        kind: 'ter',
        code: 'A',
        effective_from: '',
        text: '',
        source: '',
        note: '',
        verified: false,
    });

    function add() {
        form.post(statutoryRoutes.rateTables, {
            preserveScroll: true,
            onSuccess: () => form.reset('text', 'note'),
        });
    }

    return { form, add };
}

/** The switch of the module and the risk class of the JKK. */
export function useSettings(tenant: string, settings: StatutorySettings) {
    const form = useForm({
        tenant,
        enabled: settings.enabled,
        risk_class: String(settings.risk_class),
    });

    function save() {
        form.transform((data) => ({ ...data, risk_class: Number(data.risk_class) })).put(statutoryRoutes.settings, {
            preserveScroll: true,
        });
    }

    return { form, save };
}

/** Loads the rates the application ships with, each with the regulation it comes from. */
export function useDefaultRates(tenant: string) {
    const form = useForm({ tenant });

    return {
        form,
        load: () => form.post(statutoryRoutes.defaultRates, { preserveScroll: true }),
    };
}

type Exclusion = { on: boolean; reason: string };

/** The tax status of one employee, and the contributions they are left out of. */
export function useEmployeeTax(tenant: string) {
    const form = useForm({
        tenant,
        status: '',
        tax_borne: false,
        gross_up: false,
        foreign_national: false,
        residency: 'domestic',
        domestic_from: '',
        domestic_until: '',
    });
    const chosen = ref<TaxEmployee | null>(null);
    const exclusions = reactive<Record<ContributionKind, Exclusion>>(emptyExclusions());

    function choose(employee: TaxEmployee | null) {
        form.clearErrors();
        chosen.value = employee;
        form.status = employee?.status ?? '';
        form.tax_borne = employee?.tax_borne ?? false;
        form.gross_up = employee?.gross_up ?? false;
        form.foreign_national = employee?.foreign_national ?? false;
        form.residency = employee?.residency ?? 'domestic';
        form.domestic_from = employee?.domestic_from ?? '';
        form.domestic_until = employee?.domestic_until ?? '';
        Object.assign(exclusions, emptyExclusions());
        for (const one of employee?.left_out ?? []) {
            exclusions[one.kind] = { on: true, reason: one.reason };
        }
    }

    function save() {
        if (!chosen.value) {
            return;
        }
        const left_out = (Object.keys(exclusions) as ContributionKind[])
            .filter((kind) => exclusions[kind].on)
            .map((kind) => ({ kind, reason: exclusions[kind].reason }));
        form.transform((data) => ({
            ...data,
            // A gross up is only for tax the company bears.
            gross_up: data.tax_borne && data.gross_up,
            domestic_from: data.domestic_from || null,
            domestic_until: data.domestic_until || null,
            left_out,
        })).put(statutoryRoutes.employee(chosen.value.id), {
            preserveScroll: true,
            onSuccess: () => choose(null),
        });
    }

    /** What is wrong with the exclusions, which the server names by their place in the list. */
    function leftOutError(): string | undefined {
        return Object.entries(form.errors).find(([key]) => key.startsWith('left_out'))?.[1];
    }

    return { form, chosen, exclusions, choose, save, leftOutError };
}

function emptyExclusions(): Record<ContributionKind, Exclusion> {
    return Object.fromEntries(
        (Object.keys(contributionLabels) as ContributionKind[]).map((kind) => [kind, { on: false, reason: '' }]),
    ) as Record<ContributionKind, Exclusion>;
}

/** A holiday THR is paid for. */
export function useHoliday(tenant: string, month: string) {
    const form = useForm({ tenant, name: '', holiday_on: '', period: month });

    function add() {
        form.post(statutoryRoutes.holidays, {
            preserveScroll: true,
            onSuccess: () => form.reset('name', 'holiday_on'),
        });
    }

    const removing = useForm({});

    function remove(holiday: Holiday, done: () => void) {
        removing.delete(statutoryRoutes.holiday(holiday.id), {
            preserveScroll: true,
            onSuccess: done,
        });
    }

    return { form, add, removing, remove };
}
