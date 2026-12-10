export type Permission =
    | 'emulator.view'
    | 'emulator.power'
    | 'emulator.reload'
    | 'plugins.view'
    | 'plugins.toggle'
    | 'admins.view'
    | 'admins.manage'
    | 'roles.manage'
    | 'audit.view';

export type AuthUser = { id: number; name: string; username: string; is_super_admin: boolean };

export type Auth = { user: AuthUser | null; permissions: string[] };

export type SharedProps = {
    name: string;
    status: string | null;
    error: string | null;
    auth: Auth;
};

export type EmulatorStatus = { service: 'running' | 'stopped' | 'unknown'; rcon: boolean };

export type ReloadTarget = { key: string; label: string };

export type Plugin = {
    id: string | null;
    name: string;
    version: string | null;
    state: string;
    detail: string;
    enabled: boolean;
    can_toggle: boolean;
};

export type Admin = {
    id: number;
    name: string;
    username: string;
    is_super_admin: boolean;
    roles: { id: number; name: string }[];
};

export type RoleOption = { id: number; name: string; assignable: boolean };

export type Role = { id: number; name: string; permissions: string[]; editable: boolean };

export type PermissionOption = { key: string; group: string; label: string; grantable: boolean };

export type AuditEntry = {
    id: number;
    username: string;
    action: string;
    target: string | null;
    ip: string | null;
    created_at: string;
};

export type PaginatorLink = { url: string | null; label: string; page?: number; active: boolean };

export type Paginated<T> = {
    current_page: number;
    data: T[];
    first_page_url: string;
    from: number | null;
    last_page: number;
    last_page_url: string;
    links: PaginatorLink[];
    next_page_url: string | null;
    path: string;
    per_page: number;
    prev_page_url: string | null;
    to: number | null;
    total: number;
};

declare module '@inertiajs/core' {
    export interface InertiaConfig {
        sharedPageProps: SharedProps;
    }
}
