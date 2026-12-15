/** The permissions a person may hold in a tenant, as `auth.can` lists them. */
export type Permission =
    | 'employees.view'
    | 'employees.create'
    | 'employees.update'
    | 'employees.delete'
    | 'employees.import'
    | 'employees.export'
    | 'employees.invite'
    | 'employees.sensitive'
    | 'permissions.manage'
    | 'self.view'
    | 'self.update'
    | 'attendance.view'
    | 'attendance.manage'
    | 'attendance.approve'
    | 'leave.manage'
    | 'overtime.manage'
    | 'payroll.manage'
    | 'announcements.manage'
    | 'notifications.manage';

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
    /** Limited to some branches: company-wide settings are closed to them. */
    restricted?: boolean;
    /** Notices waiting in the person's bell. */
    unread: number;
};

/** The roles every tenant has, as `people` pages list them. */
export type Role = 'employee' | 'hr_officer' | 'hr_manager';

/** One value of a fixed list and its Indonesian label, as the server sends `statuses` and `genders`. */
export type Choice<T extends string> = {
    value: T;
    label: string;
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
    /** A new attendance machine's key, shown once. */
    machine_secret?: { id: number; secret: string };
    machine_import?: { accepted: number; duplicate: number; rejected: { line: number; reason: string }[] };
};

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        sharedPageProps: PageProps;
        flashDataType: Flash;
    }
}
