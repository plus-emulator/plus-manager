import type { Admin, AuthUser, Permission, PermissionOption, Role, RoleOption } from '@/types';
import type { DemoPage, DemoRequest } from './types';

function option(key: Permission, group: string, label: string, grantable = true): PermissionOption {
    return { key, group, label, grantable };
}

const permissions = [
    option('emulator.view', 'Emulator', 'See the emulator status'),
    option('emulator.power', 'Emulator', 'Start, stop and restart the emulator'),
    option('emulator.reload', 'Emulator', 'Reload emulator data'),
    option('plugins.view', 'Plugins', 'See the plugins'),
    option('plugins.toggle', 'Plugins', 'Switch plugins on and off'),
    option(
        'plugins.install',
        'Plugins',
        'Upload and delete plugins. A plugin runs code on the server and in the client',
        false,
    ),
    option('admins.view', 'Admins', 'See the admins'),
    option('admins.manage', 'Admins', 'Create, change and delete admins'),
    option('roles.manage', 'Admins', 'Create, change and delete roles'),
    option('audit.view', 'Audit', 'See the audit log'),
    option('server.view', 'Server', 'See the server resources and services'),
    option('services.power', 'Server', 'Start, stop and restart hotel services'),
    option('services.logs', 'Server', 'Read service logs'),
    option('webserver.view', 'Web server', 'See the web server sites and config'),
    option('webserver.manage', 'Web server', 'Change the web server config'),
    option('firewall.view', 'Firewall', 'See the firewall rules'),
    option('firewall.manage', 'Firewall', 'Change the firewall rules and switch it on and off'),
    option('assets.view', 'Assets', 'Browse the hotel assets'),
    option('assets.manage', 'Assets', 'Upload and delete hotel assets', false),
    option('themes.view', 'Themes', 'See the themes'),
    option('themes.manage', 'Themes', 'Choose themes'),
    option('hotel.view', 'Hotel settings', 'See hotel settings'),
    option('hotel.manage', 'Hotel settings', 'Change hotel settings'),
    option('hotel_roles.view', 'Hotel roles', 'See the hotel roles and what each role may do'),
    option(
        'hotel_roles.manage',
        'Hotel roles',
        'Create, change and delete hotel roles. A role can give players staff powers in the hotel',
    ),
    option('database.view', 'Database', 'See database'),
    option('database.browse', 'Database', 'Browse approved rows'),
    option('database.query', 'Database', 'Run limited SELECT queries'),
    option('database.create', 'Database', 'Create approved rows'),
    option('database.edit', 'Database', 'Edit hotel data, including prices and balances'),
    option('database.delete', 'Database', 'Delete one approved row'),
    option('database.manage', 'Database', 'Check supported tables'),
    option('database.analyze', 'Database', 'Refresh table statistics'),
    option('furniture.view', 'Furniture', 'See furniture'),
    option('furniture.manage', 'Furniture', 'Edit furniture and import asset bundles'),
    option('catalogue.view', 'Catalogue', 'See catalogue'),
    option('catalogue.manage', 'Catalogue', 'Edit pages, offers and prices'),
    option('clothing.view', 'Clothing', 'See the clothing'),
    option('clothing.manage', 'Clothing', 'Import clothing and change who can wear it'),
    option('maintenance.view', 'Maintenance', 'See updates and backups'),
    option('updates.manage', 'Maintenance', 'Check for and install updates'),
    option('backups.create', 'Maintenance', 'Create backups'),
    option('backups.restore', 'Maintenance', 'Restore the hotel database or assets'),
];

export const ownerPermissions = permissions.map(({ key }) => key);

const roles = new Map<number, Role>();
const staff = new Map<number, AuthUser & { roleIds: number[] }>();
let nextRole = 1;
let nextAdmin = 1;

function saveRole(name: string, permissions: Permission[], id = nextRole++) {
    roles.set(id, { id, name, permissions, editable: true });
}

function saveAdmin(name: string, username: string, is_super_admin: boolean, roleIds: number[], id = nextAdmin++) {
    staff.set(id, { id, name, username, is_super_admin, roleIds });
}

saveRole('Catalogue editor', ['catalogue.view', 'catalogue.manage', 'furniture.view', 'furniture.manage']);
saveRole('Server operator', [
    'server.view',
    'services.logs',
    'services.power',
    'emulator.view',
    'emulator.power',
    'emulator.reload',
]);
saveRole('Support', ['hotel.view', 'clothing.view', 'catalogue.view', 'audit.view']);
saveAdmin('Demo owner', 'demo', true, []);
saveAdmin('Sample editor', 'editor', false, [1]);
saveAdmin('Sample operator', 'operator', false, [2, 3]);

function sortedRoles() {
    return [...roles.values()].sort((a, b) => a.name.localeCompare(b.name));
}

function rolesPage(status?: string, errors?: DemoPage['errors']): DemoPage {
    return { component: 'Roles/Index', url: '/roles', props: { roles: sortedRoles(), permissions }, status, errors };
}

function adminsPage(status?: string, errors?: DemoPage['errors']): DemoPage {
    const options: RoleOption[] = sortedRoles().map(({ id, name }) => ({ id, name, assignable: true }));
    const admins: Admin[] = [...staff.values()].map(({ roleIds, ...admin }) => ({
        ...admin,
        roles: options.filter((role) => roleIds.includes(role.id)),
        editable: admin.id !== 1,
        deletable: admin.id !== 1,
        login_editable: admin.id !== 1,
        super_admin_editable: admin.id !== 1,
    }));
    admins.sort((a, b) => a.username.localeCompare(b.username));
    return { component: 'Admins/Index', url: '/admins', props: { admins, roles: options }, status, errors };
}

function roleAction(method: string, id: number | undefined, data: DemoRequest['data']): DemoPage | undefined {
    if (method === 'get' && id === undefined) return rolesPage();
    if (id !== undefined && !roles.has(id)) return;
    if (method === 'delete' && id !== undefined) {
        roles.delete(id);
        for (const admin of staff.values()) admin.roleIds = admin.roleIds.filter((role) => role !== id);
        return rolesPage('The role is deleted.');
    }
    if (method !== (id === undefined ? 'post' : 'put')) return;
    const name = typeof data.name === 'string' ? data.name.trim() : '';
    if (!name || name.length > 255) return rolesPage(undefined, { name: 'Enter a role name of up to 255 characters.' });
    if (sortedRoles().some((role) => role.id !== id && role.name.toLowerCase() === name.toLowerCase())) {
        return rolesPage(undefined, { name: 'A role with this name already exists.' });
    }
    const selected = data.permissions;
    const granted = permissions.filter(
        (option) => option.grantable && Array.isArray(selected) && selected.includes(option.key),
    );
    if (!Array.isArray(selected) || selected.length !== granted.length) {
        return rolesPage(undefined, { permissions: 'Choose permissions available in the demo.' });
    }
    saveRole(
        name,
        granted.map((option) => option.key),
        id,
    );
    return rolesPage(id === undefined ? 'The role is created.' : 'The role is saved.');
}

function adminAction(method: string, id: number | undefined, data: DemoRequest['data']): DemoPage | undefined {
    if (method === 'get' && id === undefined) return adminsPage();
    if (id !== undefined && (id === 1 || !staff.has(id))) return;
    if (method === 'delete' && id !== undefined) {
        staff.delete(id);
        return adminsPage('The admin is deleted.');
    }
    if (method !== (id === undefined ? 'post' : 'put')) return;
    const name = typeof data.name === 'string' ? data.name.trim() : '';
    const username = typeof data.username === 'string' ? data.username.trim().toLowerCase() : '';
    const errors: Record<string, string> = {};
    if (!name || name.length > 255) errors.name = 'Enter a name of up to 255 characters.';
    if (!/^[a-z0-9._-]{3,32}$/.test(username)) {
        errors.username = 'Use 3 to 32 letters, numbers, dots, underscores or dashes.';
    } else if ([...staff.values()].some((admin) => admin.id !== id && admin.username === username)) {
        errors.username = 'An admin with this username already exists.';
    }
    const selected = data.roles;
    const roleIds = [...roles.keys()].filter((role) => Array.isArray(selected) && selected.includes(role));
    if (!Array.isArray(selected) || roleIds.length !== selected.length) errors.roles = 'Choose an existing role.';
    if (roleIds.length > 100) errors.roles = 'Choose up to 100 roles.';
    if (Object.keys(errors).length) return adminsPage(undefined, errors);
    saveAdmin(name, username, data.is_super_admin === true, roleIds, id);
    return adminsPage(id === undefined ? 'The admin is created.' : 'The admin is saved.');
}

export function access({ path, method, data }: DemoRequest): DemoPage | undefined {
    const match = /^\/(roles|admins)(?:\/(\d+))?$/.exec(path);
    if (!match) return;
    const id = match[2] ? Number(match[2]) : undefined;
    return match[1] === 'roles' ? roleAction(method, id, data) : adminAction(method, id, data);
}
