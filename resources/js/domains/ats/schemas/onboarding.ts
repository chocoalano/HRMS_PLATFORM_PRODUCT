/**
 * Labels of conversion and onboarding, and what can be told about their forms before sending them.
 * The server checks everything again.
 */
import { endingTypes, type EmploymentType } from '@/domains/employees';
import { typedRupiah } from '@/shared/lib/format';
import { phoneShown } from './candidate';
import type {
    ConversionDraft,
    ConversionSuggestion,
    Match,
    OnboardingTask,
    OnRecord,
    Readiness,
    TaskGroup,
    TaskKind,
    Template,
    TemplateItem,
} from '../types/onboarding';

export const taskGroupLabels: Record<TaskGroup, string> = {
    hr: 'HR',
    it: 'IT',
    ga: 'Umum (GA)',
    employee: 'Karyawan baru',
    manager: 'Atasan',
};

export const taskKindLabels: Record<TaskKind, string> = {
    email: 'Email',
    laptop: 'Laptop',
    access_card: 'Kartu akses',
    documents: 'Dokumen',
    orientation: 'Orientasi',
    profile: 'Data karyawan',
    salary: 'Gaji',
    other: 'Lainnya',
};

export const readinessLabels: Record<Readiness, string> = {
    missing: 'Tidak diminta',
    open: 'Belum',
    late: 'Terlambat',
    done: 'Siap',
};

export function readinessVariant(state: Readiness): 'default' | 'outline' | 'destructive' | 'secondary' {
    if (state === 'late') return 'destructive';
    if (state === 'done') return 'default';

    return state === 'open' ? 'secondary' : 'outline';
}

export const sameAsLabels: Record<Match['how'], string> = {
    nik: 'NIK sama',
    email: 'Email sama',
    phone: 'Telepon sama',
};

/** Someone on record who still works here leaves linking as the only way. */
export const mustLink = (matches: Match[]) => matches.some((match) => !match.former);

export function conversionDraft(suggestion: ConversionSuggestion, matches: Match[]): ConversionDraft {
    const linking = mustLink(matches);

    return {
        mode: linking ? 'link' : 'create',
        employee_id: linking && matches.length === 1 ? String(matches[0].id) : '',
        employee_number: '',
        full_name: suggestion.full_name,
        email: suggestion.email ?? '',
        phone: phoneShown(suggestion.phone),
        birth_date: suggestion.birth_date ?? '',
        gender: '',
        department: suggestion.department ?? '',
        position: suggestion.position,
        address: '',
        hire_date: suggestion.hire_date ?? '',
        employment_type: '',
        contract_end: '',
        nik: '',
        salary: suggestion.salary ? String(suggestion.salary) : '',
        record_salary: false,
        keep_cv: false,
        confirm_no_offer: false,
        confirm_former: false,
    };
}

export const needsContractEnd = (type: string) => endingTypes.includes(type as EmploymentType);

export type ConversionProblems = Partial<Record<keyof ConversionDraft, string>>;

export function conversionProblems(
    draft: ConversionDraft,
    context: { matches: Match[]; onRecord?: OnRecord; offerAccepted: boolean },
): ConversionProblems {
    const problems: ConversionProblems = {};
    const creating = draft.mode === 'create';

    if (!draft.hire_date) problems.hire_date = 'Isi tanggal mulai bekerja.';
    if (!creating && !draft.employee_id) problems.employee_id = 'Pilih karyawan yang cocok dari daftar.';
    if (!context.offerAccepted && !draft.confirm_no_offer)
        problems.confirm_no_offer = 'Tegaskan bahwa kandidat ini dijadikan karyawan tanpa offer.';
    if (draft.salary && !/^[1-9]\d*$/.test(typedRupiah(draft.salary)))
        problems.salary = 'Gaji harus berupa angka bulat.';
    if (!creating) return problems;

    if (!draft.employee_number.trim()) problems.employee_number = 'Isi nomor karyawan.';
    if (!draft.full_name.trim()) problems.full_name = 'Isi nama lengkap.';
    if (!draft.employment_type) problems.employment_type = 'Pilih jenis hubungan kerja.';
    if (needsContractEnd(draft.employment_type) && !draft.contract_end)
        problems.contract_end = 'Isi akhir kontrak untuk jenis ini.';
    if (draft.nik && !/^\d{16}$/.test(draft.nik)) problems.nik = 'NIK harus 16 angka.';
    if ((context.matches.length || context.onRecord === 'former') && !draft.confirm_former)
        problems.confirm_former = 'Tegaskan bahwa data baru tetap dibuat.';

    return problems;
}

/** What is sent: only the fields of the way chosen, and nothing left empty. */
export function conversionPayload(draft: ConversionDraft): Record<string, string | boolean> {
    const shared = ['mode', 'hire_date', 'salary', 'record_salary', 'keep_cv', 'confirm_no_offer'] as const;
    const creating = [
        'employee_number',
        'full_name',
        'email',
        'phone',
        'birth_date',
        'gender',
        'department',
        'position',
        'address',
        'employment_type',
        'contract_end',
        'nik',
        'confirm_former',
    ] as const;
    const names = [...shared, ...(draft.mode === 'create' ? creating : (['employee_id'] as const))];

    return Object.fromEntries(
        names
            .filter((name) => name !== 'contract_end' || needsContractEnd(draft.employment_type))
            .map((name) => [name, name === 'salary' ? typedRupiah(draft.salary) : draft[name]] as const)
            .filter(([, value]) => value !== ''),
    );
}

/** Open tasks first, the earliest due at the top. */
export function ordered(tasks: OnboardingTask[]): OnboardingTask[] {
    return [...tasks].sort(
        (a, b) => Number(a.done) - Number(b.done) || a.due_on.localeCompare(b.due_on) || a.id - b.id,
    );
}

export const blankItem = (): TemplateItem => ({
    title: '',
    group: 'hr',
    kind: 'other',
    due_days: 0,
    owner_employee_id: null,
    requires_evidence: false,
    depends_on: [],
});

/** Takes one item out, and keeps the others pointing at the same tasks as before. */
export function withoutItem(items: TemplateItem[], place: number): TemplateItem[] {
    return items
        .filter((_, at) => at + 1 !== place)
        .map((item) => ({
            ...item,
            depends_on: item.depends_on.filter((on) => on !== place).map((on) => (on > place ? on - 1 : on)),
        }));
}

/** When a task is due, as a template says it. */
export function dueSentence(days: number): string {
    if (days === 0) return 'Pada hari pertama';

    return days < 0 ? `${-days} hari sebelum mulai` : `${days} hari sesudah mulai`;
}

export function templateProblem(template: Pick<Template, 'name' | 'items'>): string | null {
    if (!template.name.trim()) return 'Isi nama templatnya.';
    if (!template.items.length) return 'Isi paling sedikit satu tugas.';
    if (template.items.some((item) => !item.title.trim())) return 'Setiap tugas perlu judul.';
    if (template.items.some((item) => !Number.isInteger(item.due_days) || item.due_days < -90 || item.due_days > 365))
        return 'Tenggat paling awal 90 hari sebelum dan paling lambat 365 hari sesudah mulai.';

    return null;
}
