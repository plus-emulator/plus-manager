import type { DemoPage, DemoRequest } from './types';

type Role = {
    id: number;
    slug: string;
    name: string;
    description: string;
    weight: number;
    security_level: number;
    badge_code: string;
    is_staff: boolean;
    is_hidden: boolean;
    members: number;
    permissions: string[];
    limits: Record<string, number>;
};

function key(name: string, description: string) {
    return { key: name, category: name.split('.')[0], description };
}

const keys = [
    key('buildtool.use', 'Uses the build tool in rooms they may build in'),
    key('catalog.pages.administrator', 'Allows catalog pages administrator.'),
    key('catalog.pages.vip', 'Allows catalog pages vip.'),
    key('chat.filter_bypass', 'Allows chat filter bypass.'),
    key('command.alert', 'Allows command alert.'),
    key('command.ban', 'Allows command ban.'),
    key('command.kick', 'Allows command kick.'),
    key('command.mute', 'Allows command mute.'),
    key('command.update_catalog', 'Allows command update catalog.'),
    key('fishing.rod', 'Fishes with a rod in any room'),
    key('moderation.tool', 'Allows moderation tool.'),
    key('moderation.ticket_queue', 'Allows moderation ticket queue.'),
    key('navigator.searches.vip', 'Allows navigator searches vip.'),
    key('room.enter_full', 'Allows room enter full.'),
    key('room.item_take', 'Allows room item take.'),
    key('room.user_limit.override', 'Allows room user limit override.'),
    key('staff.events', 'Allows staff events.'),
];

const limit_keys = [
    { key: 'limit.daily_respects', label: 'Respects a player can give each day', fallback: 10 },
    { key: 'limit.daily_pet_respects', label: 'Pet respects a player can give each day', fallback: 10 },
    { key: 'limit.name_change_frequency', label: 'Name changes each week', fallback: 0 },
    { key: 'limit.currency_credits', label: 'Extra credits at each payout', fallback: 0 },
    { key: 'limit.rooms', label: 'Rooms a player can own', fallback: 50 },
];

function role(id: number, slug: string, name: string, weight: number, level: number, extra: Partial<Role>): Role {
    return {
        id,
        slug,
        name,
        description: '',
        weight,
        security_level: level,
        badge_code: '',
        is_staff: false,
        is_hidden: false,
        members: 0,
        permissions: [],
        limits: {},
        ...extra,
    };
}

const roles: Role[] = [
    role(1, 'default', 'User', 0, 1, {
        members: 455,
        permissions: ['buildtool.use', 'fishing.rod', 'command.clubnx'],
        limits: { 'limit.daily_respects': 10, 'limit.daily_pet_respects': 10 },
    }),
    role(11, 'vip', 'Silver VIP', 10, 1, {
        badge_code: 'SVIP',
        members: 8,
        permissions: ['catalog.pages.vip', 'navigator.searches.vip', 'room.enter_full'],
        limits: { 'limit.currency_credits': 200 },
    }),
    role(3, 'moderator', 'Moderator', 30, 3, {
        badge_code: 'MOD',
        is_staff: true,
        permissions: ['command.alert', 'command.kick', 'command.mute', 'moderation.tool', 'moderation.ticket_queue'],
    }),
    role(9, 'owner', 'Owner', 90, 7, { badge_code: 'OWNR', is_staff: true, members: 2, permissions: ['*'] }),
];

function text(value: unknown) {
    return typeof value === 'string' ? value.trim() : '';
}

function page(status?: string, errors?: Record<string, string>): DemoPage {
    roles.sort((left, right) => left.weight - right.weight || left.id - right.id);
    return {
        component: 'HotelRoles/Index',
        url: '/hotel-roles',
        props: {
            hotel: { roles: structuredClone(roles), keys, limit_keys },
            problem: null,
            can_manage: true,
            can_use_wildcards: true,
        },
        status,
        errors,
    };
}

function details(target: Role, data: Record<string, unknown>) {
    target.name = text(data.name);
    target.description = text(data.description);
    target.weight = Number(data.weight);
    target.security_level = Number(data.security_level);
    target.badge_code = text(data.badge_code);
    target.is_staff = data.is_staff === true;
    target.is_hidden = data.is_hidden === true;
}

export function hotelRoles({ path, method, data }: DemoRequest): DemoPage | undefined {
    if (path === '/hotel-roles' && method === 'get') return page();
    if (path === '/hotel-roles' && method === 'post') {
        const slug = text(data.slug);
        if (!/^[a-z][a-z0-9_]{1,47}$/.test(slug))
            return page(undefined, { slug: 'Use lowercase letters, numbers and _.' });
        if (roles.some((item) => item.slug === slug)) return page(undefined, { slug: 'This slug exists already.' });
        const created = role(Math.max(...roles.map((item) => item.id)) + 1, slug, '', 0, 1, {});
        details(created, data);
        roles.push(created);
        return page('Saved. Reload Ranks and permissions on the Emulator page to apply the changes.');
    }
    const match = /^\/hotel-roles\/(\d+)(\/access)?$/.exec(path);
    const target = roles.find((item) => item.id === Number(match?.[1]));
    if (!match || !target) return;
    if (match[2] && method === 'put') {
        target.permissions = (data.permissions as string[]) ?? [];
        target.limits = Object.fromEntries(
            ((data.limits as { key: string; value: number }[]) ?? []).map(({ key, value }) => [key, value]),
        );
        return page('Saved and reloaded Ranks and permissions.');
    }
    if (method === 'put') {
        details(target, data);
        return page('Saved and reloaded Ranks and permissions.');
    }
    if (method === 'delete' && target.slug !== 'default') {
        roles.splice(roles.indexOf(target), 1);
        return page('Saved and reloaded Ranks and permissions.');
    }
}
