import type { ClientPlugin, HotelService, Plugin, ReloadTarget, Resources, Theme } from '@/types';
import type { DemoPage, DemoRequest } from './types';

const gib = 1024 ** 3;
const started = Date.now();
const sample: Resources = {
    host: { name: 'hotel-demo', os: 'Debian 13', kernel: '6.12' },
    cpu: { model: 'AMD EPYC', cores: 4, usage: 24, per_core: [16, 25, 35, 20] },
    load: [0.96, 0.81, 0.72],
    memory: { total: 8 * gib, available: 5 * gib, cached: gib, swap_total: 2 * gib, swap_free: 2 * gib },
    get uptime() {
        return 256182 + Math.floor((Date.now() - started) / 1000);
    },
    disks: [
        { mount: '/', size: 80 * gib, used: 23 * gib, available: 57 * gib },
        { mount: '/srv', size: 120 * gib, used: 41 * gib, available: 79 * gib },
    ],
    network: { received: 5 * gib, sent: 18 * gib, receive_rate: 184320, send_rate: 755712 },
    processes: { running: 3, total: 125 },
    connections: 243,
};

const emulator: HotelService = {
    name: 'plusemu',
    label: 'Emulator',
    state: 'running',
    can_stop: true,
    is_emulator: true,
};
const hotelServices: HotelService[] = [
    emulator,
    { name: 'nginx', label: 'Web server', state: 'running', can_stop: false, is_emulator: false },
    { name: 'mariadb', label: 'Database', state: 'running', can_stop: false, is_emulator: false },
    { name: 'redis', label: 'Cache', state: 'running', can_stop: true, is_emulator: false },
];

const reloads: ReloadTarget[] = [
    { key: 'catalog', label: 'Catalog' },
    { key: 'items', label: 'Furniture' },
    { key: 'navigator', label: 'Navigator' },
    { key: 'ranks', label: 'Ranks and permissions' },
    { key: 'server_settings', label: 'Server settings' },
    { key: 'filter', label: 'Word filter' },
    { key: 'bans', label: 'Bans' },
    { key: 'quests', label: 'Quests' },
    { key: 'vouchers', label: 'Vouchers' },
];

const logs = new Map<string, string[]>();

function record(service: HotelService, message: string, time = Date.now()) {
    const lines = logs.get(service.name) ?? [];
    lines.push(`${new Date(time).toISOString()}  ${service.name}  ${message}`);
    logs.set(service.name, lines.slice(-200));
}

for (const service of hotelServices) {
    record(service, `Starting ${service.label}.`, started - 120000);
    record(service, 'Ready for connections.', started - 118000);
}
record(emulator, 'Hotel open for players.', started - 117000);

const plugins = [
    { id: 'daily-rewards', name: 'Daily Rewards', enabled: true },
    { id: 'room-events', name: 'Room Events', enabled: false },
    { id: 'badge-tracker', name: 'Badge Tracker', enabled: true },
];

const packageInfo = {
    version: '1.0.0',
    authors: ['Hotel team'],
    changed: Math.floor(started / 1000) - 86400,
    problem: null,
};
const clientPlugins: ClientPlugin[] = [
    { ...packageInfo, id: 'quick-chat', name: 'Quick Chat', api: '1', size: 32811, enabled: true },
    { ...packageInfo, id: 'room-clock', name: 'Room Clock', api: '1', size: 11438, enabled: false },
];
const themes: Theme[] = [
    { ...packageInfo, id: 'midnight', name: 'Midnight', size: 120311, has_code: false, active: true, choice: true },
    { ...packageInfo, id: 'lagoon', name: 'Lagoon', size: 87321, has_code: false, active: false, choice: true },
    { ...packageInfo, id: 'arcade', name: 'Arcade', size: 188402, has_code: false, active: false, choice: false },
];
let standard = true;

function themePage(): DemoPage {
    return {
        component: 'Themes/Index',
        url: '/themes',
        props: { configured: true, standard, settings_error: null, themes, max_upload_mb: 0 },
    };
}

function saveThemes({ active, choices, standard: allowStandard }: DemoRequest['data']): DemoPage {
    const installed = (id: unknown) => themes.some((theme) => theme.id === id);
    if (active !== '' && !installed(active)) {
        return { ...themePage(), errors: { active: 'Pick an installed theme.' } };
    }
    if (!Array.isArray(choices) || !choices.every(installed) || (!allowStandard && choices.length === 0)) {
        return { ...themePage(), errors: { choices: 'Pick at least one installed theme or allow the standard look.' } };
    }
    if (typeof allowStandard !== 'boolean') {
        return { ...themePage(), errors: { standard: 'Choose whether players can use the standard look.' } };
    }
    for (const theme of themes) {
        theme.active = active === theme.id;
        theme.choice = choices.includes(theme.id);
    }
    standard = allowStandard;
    return { ...themePage(), status: 'Theme settings saved.' };
}

function pluginPage(): DemoPage {
    const available = emulator.state === 'running';
    const serverPlugins: Plugin[] = plugins.map((plugin) => ({
        ...plugin,
        version: '1.0.0',
        state: plugin.enabled ? 'Active' : 'Disabled',
        detail: '',
        can_toggle: true,
        installed: true,
    }));
    return {
        component: 'Plugins/Index',
        url: '/plugins',
        props: {
            available,
            plugins: available ? serverPlugins : [],
            server_configured: true,
            unlisted_server_plugins: [],
            client_configured: true,
            client_settings_error: null,
            client_plugins: clientPlugins,
            max_upload_mb: 0,
        },
    };
}

function emulatorStatus() {
    return { service: emulator.state, rcon: emulator.state === 'running' };
}

function emulatorPage(): DemoPage {
    return { component: 'Emulator/Show', url: '/emulator', props: { emulator: emulatorStatus(), reloads } };
}

function serverResources(): Resources {
    const running = emulator.state === 'running';
    const tick = Math.floor((Date.now() - started) / 5000);
    const per_core = sample.cpu.per_core.map((load, index) =>
        Math.round((running ? load : 5) + 4 * Math.sin(tick + index)),
    );
    const usage = per_core.reduce((sum, value) => sum + value, 0) / per_core.length;
    return {
        ...sample,
        cpu: { ...sample.cpu, per_core, usage },
        connections: running ? 243 + Math.round(12 * Math.sin(tick)) : 8,
        memory: { ...sample.memory, available: running ? 5 * gib : 6 * gib },
    };
}

function serverPage(): DemoPage {
    return {
        component: 'Server/Index',
        url: '/server',
        props: { resources: serverResources(), services: hotelServices },
    };
}

function power(service: HotelService, action: unknown, page: () => DemoPage): DemoPage {
    if (action !== 'start' && action !== 'restart' && action !== 'stop') {
        return { ...page(), errors: { action: 'Choose start, restart or stop.' } };
    }
    if (action === 'stop' && !service.can_stop) {
        return { ...page(), errors: { action: 'The panel needs this service. Restart it instead.' } };
    }
    service.state = action === 'stop' ? 'stopped' : 'running';
    const result = { start: 'started', restart: 'restarted', stop: 'stopped' };
    const status = `${service.label} ${result[action]}.`;
    record(service, status);
    return { ...page(), status };
}

export function dashboard(): DemoPage {
    return { component: 'Dashboard', url: '/', props: { resources: serverResources(), emulator: emulatorStatus() } };
}

export function services({ path, method, data }: DemoRequest): DemoPage | undefined {
    if (method === 'get') {
        if (path === '/') return dashboard();
        if (path === '/server') return serverPage();
        if (path === '/emulator') return emulatorPage();
        if (path === '/themes') return themePage();
        if (path === '/plugins') return pluginPage();
        const service = hotelServices.find(({ name }) => path === `/server/services/${name}/logs`);
        if (service) {
            return {
                component: 'Server/Logs',
                props: { service, log: logs.get(service.name)?.join('\n') ?? '', read_error: null },
            };
        }
    }

    if (method === 'post') {
        if (path === '/emulator/power') return power(emulator, data.action, emulatorPage);
        const service = hotelServices.find(({ name }) => path === `/server/services/${name}/power`);
        if (service) return power(service, data.action, serverPage);
        if (path === '/emulator/reloads') {
            const target = reloads.find(({ key }) => key === data.target);
            if (!target || emulator.state !== 'running') {
                return {
                    ...emulatorPage(),
                    errors: { target: 'Start the emulator and choose a reload from the list.' },
                };
            }
            const status = `Reloaded ${target.label}.`;
            record(emulator, status);
            return { ...emulatorPage(), status };
        }
    }

    if (method === 'delete') {
        const theme = themes.find((entry) => path === '/themes/' + entry.id);
        if (theme) {
            themes.splice(themes.indexOf(theme), 1);
            if (!themes.some((entry) => entry.choice)) standard = true;
            return { ...themePage(), status: theme.name + ' deleted.' };
        }
        const server = plugins.find((entry) => path === '/plugins/' + entry.id);
        const client = clientPlugins.find((entry) => path === '/client-plugins/' + entry.id);
        if (server) plugins.splice(plugins.indexOf(server), 1);
        if (client) clientPlugins.splice(clientPlugins.indexOf(client), 1);
        const plugin = server ?? client;
        if (plugin) return { ...pluginPage(), status: plugin.name + ' deleted.' };
    }
    if (method === 'put') {
        if (path === '/themes/settings') return saveThemes(data);
        const server = plugins.find(({ id }) => path === `/plugins/${id}`);
        const plugin = server ?? clientPlugins.find(({ id }) => path === `/client-plugins/${id}`);
        if (!plugin) return undefined;
        if (server && emulator.state !== 'running') {
            return { ...pluginPage(), errors: { enabled: 'Start the emulator first.' } };
        }
        if (typeof data.enabled !== 'boolean') {
            return { ...pluginPage(), errors: { enabled: 'Switch the plugin on or off.' } };
        }
        plugin.enabled = data.enabled;
        const status = `${plugin.name} switched ${plugin.enabled ? 'on' : 'off'}.`;
        if (server) record(emulator, status);
        return { ...pluginPage(), status };
    }
}
