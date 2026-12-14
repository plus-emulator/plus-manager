import type { ConfigBackup, FirewallRule, ListeningPort, Site } from '@/types';
import type { DemoPage, DemoRequest } from './types';

function field(value: unknown) {
    return typeof value === 'string' ? value.trim() : '';
}

function validPort(value: string) {
    return /^\d{1,5}$/.test(value) && Number(value) > 0 && Number(value) <= 65535;
}

function proxy(domain: string, port: string) {
    return `server {
    listen 80;
    server_name ${domain};

    location / {
        proxy_pass http://127.0.0.1:${port};
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $remote_addr;
    }
}
`;
}

let config = proxy('hotel.example', '3000') + '\n' + proxy('manager.hotel.example', '8000');
const backups: (ConfigBackup & { text: string })[] = [];
let backupNumber = 0;

function saveConfig(next: string) {
    backups.unshift({
        name: 'demo-' + ++backupNumber,
        text: config,
        size: new TextEncoder().encode(config).length,
        created_at: Math.floor(Date.now() / 1000),
    });
    if (backups.length > 30) backups.pop();
    config = next;
}

type SiteBlock = Site & { start: number; end: number };

function parseSites(text: string): SiteBlock[] | null {
    const sites: SiteBlock[] = [];
    let site: SiteBlock | undefined;
    let depth = 0;
    let start = 0;
    let words: string[] = [];
    for (const token of text.matchAll(/#[^\n]*|[{};]|[^\s#{};]+/g)) {
        const word = token[0];
        if (word.startsWith('#')) continue;
        if (word === '{') {
            if (!words.length) return null;
            if (words[0] === 'server') {
                if (site || depth || words.length !== 1) return null;
                site = { index: sites.length, start, end: 0, names: [], listen: [], kind: null, target: null };
            }
            depth++;
        } else if (word === '}') {
            if (words.length || !depth) return null;
            if (--depth === 0 && site) {
                site.end = token.index + 1;
                sites.push(site);
                site = undefined;
            }
        } else if (word === ';') {
            if (words.length < 2) return null;
            if (site) {
                const [key, ...args] = words;
                if (key === 'listen') site.listen.push(args.join(' '));
                if (key === 'server_name') site.names = site.names.concat(args);
                if (key === 'proxy_pass' || key === 'return' || key === 'root') {
                    if (key === 'proxy_pass') site.kind = 'proxy';
                    if (key === 'return') site.kind = args.length === 1 ? 'status' : 'redirect';
                    if (key === 'root') site.kind = 'files';
                    site.target = args.at(-1) ?? null;
                }
            }
        } else {
            if (!words.length) start = token.index;
            words.push(word);
            continue;
        }
        words = [];
    }
    return depth || words.length ? null : sites;
}

function editor(): DemoPage {
    return {
        component: 'WebServer/Config',
        url: '/web-server/config',
        props: {
            configured: true,
            config,
            backups: backups.map(({ name, size, created_at }) => ({ name, size, created_at })),
            read_error: null,
        },
    };
}

function sitesPage(): DemoPage {
    return {
        component: 'WebServer/Index',
        url: '/web-server',
        props: { configured: true, sites: parseSites(config), read_error: null },
    };
}

function webServer({ path, data, method }: DemoRequest): DemoPage | undefined {
    if (method === 'get' && path === '/web-server') return sitesPage();
    if (method === 'get' && path === '/web-server/config') return editor();
    if (method === 'put' && path === '/web-server/config') {
        const next = field(data.config);
        if (!next || next.length > 1048576 || !parseSites(next)) {
            return {
                ...editor(),
                errors: { config: 'Use server blocks with matching braces and end each directive with a semicolon.' },
            };
        }
        saveConfig(next + '\n');
        return { ...editor(), status: 'The demo web server config is saved.' };
    }
    if (method === 'post' && path === '/web-server/sites') {
        const domain = field(data.domain);
        const port = field(data.port);
        const labels = domain.split('.');
        const errors: Record<string, string> = {};
        if (
            domain.length > 253 ||
            labels.length < 2 ||
            !/^[a-z]+$/.test(labels.at(-1) ?? '') ||
            labels.some((label) => !/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(label))
        ) {
            errors.domain = 'Use a lowercase domain name such as shop.hotel.example.';
        } else if (parseSites(config)?.some((site) => site.names.includes(domain))) {
            errors.domain = 'A site already uses this domain.';
        }
        if (!validPort(port)) errors.port = 'Use a port from 1 to 65535.';
        if (Object.keys(errors).length) return { ...sitesPage(), errors };
        saveConfig(config + '\n' + proxy(domain, port));
        return { ...sitesPage(), status: `The site ${domain} is added.` };
    }
    if (method === 'delete') {
        const site = parseSites(config)?.find((item) => path === '/web-server/sites/' + item.index);
        if (!site || site.names[0] !== data.name) return;
        saveConfig((config.slice(0, site.start) + config.slice(site.end)).trim() + '\n');
        return { ...sitesPage(), status: `The site ${site.names[0]} is deleted.` };
    }
    if (method === 'post') {
        const backup = backups.find((item) => path === '/web-server/backups/' + item.name + '/restore');
        if (!backup) return;
        saveConfig(backup.text);
        return { ...editor(), status: 'The demo web server config is restored.' };
    }
}

let active = true;
const protectedPort = 22;

function rule(action: string, port: string, protocol: string, from: string, comment: string): FirewallRule {
    const proto = protocol === 'any' ? '' : ' proto ' + protocol;
    const note = comment ? ` comment '${comment}'` : '';
    return {
        spec: `${action}${proto} from ${from || 'any'} to any port ${port}${note}`,
        action,
        port,
        protocol,
        from: from || 'Anywhere',
        comment: comment || null,
        protected: false,
    };
}

const rules = [
    rule('allow', '22', 'tcp', '', 'Remote access'),
    rule('allow', '80,443', 'tcp', '', 'Hotel website'),
    rule('allow', '30002', 'tcp', '', 'Hotel client'),
];

function covers(ports: string, port: number) {
    return ports.split(',').some((entry) => {
        const [low, high = low] = entry.split(':').map(Number);
        return port >= low && port <= high;
    });
}

function allows(entry: FirewallRule, port: number) {
    return (
        (entry.action === 'allow' || entry.action === 'limit') &&
        entry.protocol !== 'udp' &&
        covers(entry.port ?? '', port)
    );
}

function firewallPage(): DemoPage {
    const kept = rules.filter((entry) => entry.from === 'Anywhere' && allows(entry, protectedPort));
    const ports: ListeningPort[] = [22, 80, 443, 30002, 30003].map((port) => ({
        port,
        protocol: 'tcp',
        address: '0.0.0.0',
        allowed: rules.some((entry) => allows(entry, port)),
    }));
    return {
        component: 'Firewall/Index',
        url: '/firewall',
        props: {
            configured: true,
            read_error: null,
            protected_ports: [protectedPort],
            ports,
            firewall_status: { active, incoming: 'deny', outgoing: 'allow' },
            rules: rules.map((entry) => ({ ...entry, protected: kept.length === 1 && kept[0] === entry })),
        },
    };
}

function validSource(value: string) {
    const [address, prefix, extra] = value.split('/');
    const v6 = address.includes(':');
    if (
        extra !== undefined ||
        (prefix !== undefined && (!/^\d{1,3}$/.test(prefix) || Number(prefix) > (v6 ? 128 : 32)))
    )
        return false;
    if (v6) return /^[a-fA-F0-9:.]+$/.test(address) && URL.canParse(`http://[${address}]`);
    const parts = address.split('.');
    return parts.length === 4 && parts.every((part) => /^\d{1,3}$/.test(part) && Number(part) <= 255);
}

function validRange(part: string) {
    const [low, high, extra] = part.split(':');
    return (
        validPort(low) && extra === undefined && (high === undefined || (validPort(high) && Number(high) > Number(low)))
    );
}

function addRule(data: DemoRequest['data']): DemoPage {
    const action = field(data.action);
    const port = field(data.port);
    const protocol = field(data.protocol);
    const from = field(data.from);
    const comment = field(data.comment);
    const errors: Record<string, string> = {};
    if (!['allow', 'deny', 'reject', 'limit'].includes(action)) errors.action = 'Choose a rule action.';
    if (!['tcp', 'udp', 'any'].includes(protocol)) errors.protocol = 'Choose a protocol.';
    const prefix = from.split('/')[1];
    const broad = !from || Number(prefix) < (from.includes(':') ? 16 : 8);
    if (port.length > 64 || !port.split(',').every(validRange)) {
        errors.port = 'Use a port from 1 to 65535, a range such as 6000:6007, or a list such as 80,443.';
    } else if (
        (action === 'deny' || action === 'reject') &&
        protocol !== 'udp' &&
        broad &&
        covers(port, protectedPort)
    ) {
        errors.port = 'Port 22 must stay open for remote access.';
    }
    if (protocol === 'any' && /[:,]/.test(port)) errors.protocol = 'A port range or list needs TCP or UDP.';
    if (from && !validSource(from))
        errors.from = 'Use an IP address such as 203.0.113.7 or a network such as 203.0.113.0/24.';
    if (comment && !/^[a-zA-Z0-9][a-zA-Z0-9 ._:()/-]{0,59}$/.test(comment))
        errors.comment = 'Use up to 60 letters, digits, spaces or . _ - : ( ) /.';
    if (Object.keys(errors).length) return { ...firewallPage(), errors };
    const next = rule(action, port, protocol, from, comment);
    if (rules.some((entry) => entry.spec === next.spec))
        return { ...firewallPage(), errors: { port: 'This rule already exists.' } };
    rules.push(next);
    return { ...firewallPage(), status: 'The firewall rule is added.' };
}

export function web(request: DemoRequest): DemoPage | undefined {
    const { path, method, data } = request;
    if (path === '/web-server' || path.startsWith('/web-server/')) return webServer(request);
    if (method === 'get' && path === '/firewall') return firewallPage();
    if (method === 'post' && (path === '/firewall/enable' || path === '/firewall/disable')) {
        active = path === '/firewall/enable';
        return { ...firewallPage(), status: active ? 'The firewall is on.' : 'The firewall is off.' };
    }
    if (path !== '/firewall/rules') return;
    if (method === 'post') return addRule(data);
    if (method === 'delete') {
        const index = rules.findIndex((entry) => entry.spec === data.spec);
        if (
            index < 0 ||
            !rules.some((entry, i) => i !== index && entry.from === 'Anywhere' && allows(entry, protectedPort))
        )
            return firewallPage();
        rules.splice(index, 1);
        return { ...firewallPage(), status: 'The firewall rule is deleted.' };
    }
}
