export type RateKind =
    | 'health_employee'
    | 'health_employer'
    | 'health_cap'
    | 'jht_employee'
    | 'jht_employer'
    | 'jp_employee'
    | 'jp_employer'
    | 'jp_cap'
    | 'jkk'
    | 'jkm'
    | 'ptkp'
    | 'tax_layer'
    | 'ter'
    | 'position_cost'
    | 'position_cost_cap'
    | 'no_tax_id_surcharge'
    | 'art26'
    | 'loan_cost_of_fund';

export type ContributionKind = 'health' | 'jht' | 'jp' | 'jkk' | 'jkm';

/** The rows of one kind and code that start on one day. */
export type RateGroup = {
    kind: RateKind;
    code: string;
    effective_from: string;
    rows: number;
    value: string;
    source: string;
    verified: boolean;
    note: string;
    /** The group the calculation uses today. */
    in_force: boolean;
};

export type StatutorySettings = { enabled: boolean; risk_class: number };

export type LeftOut = { kind: ContributionKind; reason: string };

export type TaxEmployee = {
    id: number;
    number: string;
    name: string;
    department: string | null;
    status: string | null;
    has_nik: boolean;
    has_npwp: boolean;
    tax_borne: boolean;
    gross_up: boolean;
    foreign_national: boolean;
    residency: 'domestic' | 'foreign';
    domestic_from: string | null;
    domestic_until: string | null;
    left_out: LeftOut[];
};

export type Holiday = {
    id: number;
    name: string;
    holiday_on: string;
    period: string;
};
