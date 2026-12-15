export type HotelRole = {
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

export type PermissionKey = { key: string; category: string; description: string };

export type LimitKey = { key: string; label: string; fallback: number };

export type HotelRoles = { roles: HotelRole[]; keys: PermissionKey[]; limit_keys: LimitKey[] };

export function isPattern(key: string) {
    return key === '*' || (key.endsWith('.*') && key.indexOf('*') === key.length - 1);
}

export function coveredBy(patterns: string[], key: string) {
    return patterns.find((pattern) => pattern === '*' || key.startsWith(pattern.slice(0, -1)));
}
