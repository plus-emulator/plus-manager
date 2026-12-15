import '../../css/app.css';
import { http, type HttpRequestConfig, type HttpResponse, type Page } from '@inertiajs/core';
import { createInertiaApp, router } from '@inertiajs/react';
import { toast } from 'sonner';

import { Toaster } from '@/components/ui/sonner';
import { TooltipProvider } from '@/components/ui/tooltip';
import AppLayout from '@/layouts/app-layout';
import type { AuditEntry, Permission, SharedProps } from '@/types';
import { maintenance } from './maintenance';
import { web } from './web';
import { access, ownerPermissions } from './access';
import { account, signedIn } from './account';
import { changeRow, database } from './database';
import { queryDatabase, readRow } from './database-query';
import { content, lookup } from './content';
import { services } from './services';
import type { DemoPage, DemoRequest } from './types';

const pages = import.meta.glob<React.ComponentType>(
    [
        '../pages/Dashboard.tsx',
        '../pages/Error.tsx',
        '../pages/Auth/*.tsx',
        '../pages/Account/Edit.tsx',
        '../pages/{Admins,Assets,Audit,Backups,Catalogue,Clothing,Database,Firewall,Furniture,Hotel,HotelRoles,Maintenance,Plugins,Roles,Server,Themes,WebServer}/Index.tsx',
        '../pages/{Assets,Emulator}/Show.tsx',
        '../pages/WebServer/Config.tsx',
        '../pages/Server/Logs.tsx',
    ],
    { eager: true, import: 'default' },
);

const auth: SharedProps['auth'] = {
    user: { id: 1, name: 'Demo owner', username: 'demo', is_super_admin: true },
    permissions: ownerPermissions,
};

function can(permission: Permission) {
    return signedIn() && ownerPermissions.includes(permission);
}

const home = window.location.pathname;
const changes: AuditEntry[] = [];
const session = performance.timeOrigin;

function audit(): DemoPage {
    const total = changes.length;
    return {
        component: 'Audit/Index',
        props: { entries: { data: changes, total, from: total ? 1 : null, to: total, last_page: 1, links: [] } },
    };
}

function record(action: string, target: string) {
    changes.unshift({
        id: changes.length + 1,
        username: 'demo',
        action,
        target,
        ip: null,
        created_at: new Date().toISOString(),
    });
}

const rowActions = new Map([
    ['post', 'database.create'],
    ['put', 'database.edit'],
    ['delete', 'database.delete'],
]);

function databaseResponse(request: DemoRequest) {
    const { path, method, data } = request;
    if (path === '/database/queries' && method === 'post') {
        const response = queryDatabase(request, can);
        record(response.result ? 'database.query' : 'database.denied', response.result?.table ?? path);
        return response;
    }
    if (path === '/database/rows' && method === 'get') {
        const response = readRow(request, can);
        record(response.result ? 'database.query' : 'database.denied', response.result?.table ?? path);
        return response;
    }
    const action = rowActions.get(method);
    if (path !== '/database/rows' || !action || !signedIn()) return { error: 'Unavailable in this demo.' };
    const response = changeRow(request, can);
    record(response.error ? 'database.denied' : action, typeof data.table === 'string' ? data.table : path);
    return response;
}

function requestFor(config: HttpRequestConfig): DemoRequest {
    const url = new URL(config.url, location.href);
    if (url.protocol === 'file:' && url.pathname !== home) {
        const directory = new URL('.', location.href).pathname;
        if (url.pathname.startsWith(directory)) url.pathname = '/' + url.pathname.slice(directory.length);
    }
    // Keep navigation and reloads on the same static HTML file, even below a subdirectory.
    const requested = url.searchParams.get('screen') ?? '/';
    const screen =
        url.pathname === home ? new URL('https://demo.invalid' + (requested.startsWith('/') ? requested : '/')) : url;
    for (const [key, value] of Object.entries(config.params ?? {})) screen.searchParams.set(key, String(value));
    const { pathname: path, searchParams: query } = screen;
    const method = config.method.toLowerCase();
    const data = typeof config.data === 'string' ? JSON.parse(config.data) : config.data;
    return { path, method, query, data: data ?? {} };
}

function visit(request: DemoRequest): Page<SharedProps> {
    const { path, method, query } = request;
    const result: DemoPage = account(request) ??
        (path === '/audit' && method === 'get' ? audit() : undefined) ??
        database(request, can) ??
        content(request) ??
        services(request) ??
        maintenance(request) ??
        web(request) ??
        access(request) ?? {
            component: 'Error',
            props: { error: { status: 404, message: 'Choose a page from the demo menu.' } },
        };
    if (method !== 'get' && result.status && !result.errors) record(result.status, path);
    const search = query.toString();
    const route = result.url ?? (search ? path + '?' + search : path);
    return {
        component: result.component,
        url: route === '/' ? home : home + '?screen=' + encodeURIComponent(route),
        props: {
            auth: signedIn() ? auth : { user: null, permissions: [] },
            name: 'Plus Manager',
            status: result.status ?? null,
            error: null,
            ...result.props,
            errors: (result.errors ?? {}) as Page['props']['errors'],
        },
        // Inertia must refresh old history entries after a change or reset.
        version: session + '-' + changes.length,
        rememberedState: {},
        flash: {},
        rescuedProps: [],
    };
}

window.addEventListener('pageshow', (event) => {
    if (event.persisted) window.location.reload();
});

window.fetch = async (input) => {
    const url = new URL(input instanceof Request ? input.url : String(input), 'https://demo.invalid');
    const result = signedIn() && lookup(url);
    return result ? Response.json(result) : new Response(null, { status: 404 });
};

http.setClient({
    async request(config): Promise<HttpResponse> {
        if (config.data instanceof FormData || config.data instanceof Blob) {
            return { status: 403, headers: {}, data: '{}' };
        }
        const request = requestFor(config);
        if (request.path === '/database/queries' || request.path === '/database/rows') {
            return {
                status: 200,
                headers: { 'content-type': 'application/json' },
                data: JSON.stringify(databaseResponse(request)),
            };
        }
        return {
            status: 200,
            headers: { 'x-inertia': 'true', 'content-type': 'application/json' },
            data: JSON.stringify(visit(request)),
        };
    },
});

router.on('success', ({ detail }) => {
    const status = detail.page.props.status;
    if (typeof status === 'string') toast.success(status);
});

void createInertiaApp({
    page: visit(requestFor({ url: location.href, method: 'get' })),
    resolve: (name) => pages['../pages/' + name + '.tsx'],
    title: (title) => title + ' - Plus Manager demo',
    layout: (name) => (name.startsWith('Auth/') || name === 'Error' ? undefined : AppLayout),
    withApp: (app) => (
        <TooltipProvider>
            {app}
            <Toaster position="bottom-right" closeButton />
        </TooltipProvider>
    ),
    progress: false,
});
