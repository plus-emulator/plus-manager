export type Permission =
    | 'emulator.view'
    | 'emulator.power'
    | 'emulator.reload'
    | 'plugins.view'
    | 'plugins.toggle'
    | 'plugins.install'
    | 'admins.view'
    | 'admins.manage'
    | 'roles.manage'
    | 'audit.view'
    | 'server.view'
    | 'services.power'
    | 'services.logs'
    | 'webserver.view'
    | 'webserver.manage'
    | 'firewall.view'
    | 'firewall.manage'
    | 'assets.view'
    | 'assets.manage'
    | 'clothing.view'
    | 'clothing.manage'
    | 'themes.view'
    | 'themes.manage'
    | 'hotel.view'
    | 'hotel.manage'
    | 'hotel_roles.view'
    | 'hotel_roles.manage'
    | 'database.view'
    | 'database.browse'
    | 'database.query'
    | 'database.create'
    | 'database.edit'
    | 'database.delete'
    | 'database.manage'
    | 'database.analyze'
    | 'furniture.view'
    | 'furniture.manage'
    | 'catalogue.view'
    | 'catalogue.manage'
    | 'maintenance.view'
    | 'updates.manage'
    | 'backups.create'
    | 'backups.restore'
    | 'backups.delete';

export type AuthUser = { id: number; name: string; username: string; is_super_admin: boolean };

export type Auth = { user: AuthUser | null; permissions: Permission[] };

export type SharedProps = {
    name: string;
    status: string | null;
    error: string | null;
    auth: Auth;
};

export type EmulatorStatus = { service: 'running' | 'stopped' | 'unknown'; rcon: boolean };

export type ReloadTarget = { key: string; label: string };

export type ServiceState = EmulatorStatus['service'];

export type HotelService = {
    name: string;
    label: string;
    state: ServiceState;
    can_stop: boolean;
    is_emulator: boolean;
};

export type Resources = {
    host: { name: string; os: string | null; kernel: string };
    cpu: { model: string | null; cores: number; usage: number; per_core: number[] };
    load: [number, number, number];
    memory: { total: number; available: number; cached: number; swap_total: number; swap_free: number };
    uptime: number;
    disks: { mount: string; size: number; used: number; available: number }[];
    network: { received: number; sent: number; receive_rate: number; send_rate: number };
    processes: { running: number; total: number };
    connections: number;
};

export type Site = {
    index: number;
    names: string[];
    listen: string[];
    kind: 'proxy' | 'redirect' | 'status' | 'files' | null;
    target: string | null;
};

export type ConfigBackup = { name: string; size: number; created_at: number };

export type FirewallStatus = { active: boolean; incoming: string | null; outgoing: string | null };

export type FirewallRule = {
    spec: string;
    action: string;
    port: string | null;
    protocol: string;
    from: string;
    comment: string | null;
    protected: boolean;
};

export type ListeningPort = { port: number; protocol: string; address: string; allowed: boolean };

export type AssetRoot = { key: string; label: string };

export type AssetEntry = {
    name: string;
    path: string;
    kind: 'folder' | 'file';
    size: number | null;
    modified: number | null;
    preview: boolean;
};

export type AssetListing = { data: AssetEntry[]; total: number; page: number; per_page: number; last_page: number };

export type Plugin = {
    id: string | null;
    name: string;
    version: string | null;
    state: string;
    detail: string;
    enabled: boolean;
    can_toggle: boolean;
    installed: boolean;
};

export type Theme = {
    id: string;
    name: string;
    version: string | null;
    authors: string[];
    size: number;
    has_code: boolean;
    changed: number;
    active: boolean;
    choice: boolean;
    problem: string | null;
};

export type ClientPlugin = {
    id: string;
    name: string;
    version: string | null;
    authors: string[];
    api: string | null;
    size: number;
    changed: number;
    enabled: boolean;
    problem: string | null;
};

export type Admin = {
    id: number;
    name: string;
    username: string;
    is_super_admin: boolean;
    editable: boolean;
    login_editable: boolean;
    super_admin_editable: boolean;
    deletable: boolean;
    roles: { id: number; name: string }[];
};

export type RoleOption = { id: number; name: string; assignable: boolean };

export type Role = { id: number; name: string; permissions: Permission[]; editable: boolean };

export type PermissionOption = { key: Permission; group: string; label: string; grantable: boolean };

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
