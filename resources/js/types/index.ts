/** The permissions a person may hold in a tenant, as `auth.can` lists them. */
export type Permission =
    | 'employees.view'
    | 'employees.create'
    | 'employees.update'
    | 'employees.delete'
    | 'employees.import'
    | 'employees.export'
    | 'permissions.manage'
    | 'self.view'
    | 'self.update';

export type User = {
    name: string;
    email: string;
};

/** The tenant the person works in now. */
export type ActiveTenant = {
    name: string;
    slug: string | null;
};

/** A tenant the platform lets the person into. `id` is what `POST /workspace` takes as `tenant`. */
export type TenantChoice = {
    id: string;
    name: string;
    slug: string | null;
};

/**
 * Who is signed in. A guest has no `user`; before a tenant is chosen there is no `tenant`. `can`
 * holds every permission, `false` without an active tenant.
 */
export type Auth = {
    user: User | null;
    tenant: ActiveTenant | null;
    tenants: TenantChoice[];
    can: Record<Permission, boolean>;
    /** Whether the platform makes the person an administrator of this app in the active tenant. */
    is_admin: boolean;
};

/** The roles every tenant has, as `people` pages list them. */
export type Role = 'employee' | 'hr_officer' | 'hr_manager';

export type EmployeeStatus = 'active' | 'inactive' | 'terminated';

export type Gender = 'male' | 'female';

/** One value of a fixed list and its Indonesian label, as the server sends `statuses` and `genders`. */
export type Choice<T extends string> = {
    value: T;
    label: string;
};

/** An employee as the employee pages receive it. Dates are `YYYY-MM-DD`. */
export type Employee = {
    id: number;
    employee_number: string;
    full_name: string;
    email: string | null;
    phone: string | null;
    birth_date: string | null;
    gender: Gender | null;
    department: string | null;
    position: string | null;
    hire_date: string | null;
    status: EmployeeStatus;
    address: string | null;
    user_id: number | null;
    created_at: string;
    updated_at: string;
};

/** A link of a paginator. The first and the last are "previous" and "next"; a gap has no `url`. */
export type PaginatorLink = {
    url: string | null;
    label: string;
    page?: number;
    active: boolean;
};

/** The framework's paginator, as a page prop. */
export type Paginator<T> = {
    data: T[];
    current_page: number;
    last_page: number;
    per_page: number;
    total: number;
    from: number | null;
    to: number | null;
    links: PaginatorLink[];
    prev_page_url: string | null;
    next_page_url: string | null;
};

/** The props every page receives besides its own. */
export type PageProps = {
    appName: string;
    auth: Auth;
};

/** A page's one-time data, in `usePage().flash`: `toast` after a write that succeeded. */
export type Flash = {
    toast?: string;
};

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        sharedPageProps: PageProps;
        flashDataType: Flash;
    }
}
