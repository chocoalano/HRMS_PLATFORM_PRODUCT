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
