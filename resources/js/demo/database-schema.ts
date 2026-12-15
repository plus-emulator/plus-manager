import type { CreateField } from '@/pages/Database/ChangeRow';
import type { FieldSchema } from '@/pages/Database/Field';
import type { Column } from '@/pages/Database/Structure';
import rules from '../../../database/browser-rows.json';
import { databaseContent } from './content';

export type Row = Record<string, string | null>;
export type Table = {
    name: string;
    columns: Column[];
    rows: Row[];
    browsable: boolean;
    maintainable: boolean;
    create_fields: CreateField[];
    deletable: boolean;
    update?: (index: number, patch: Row) => void;
};

function column(
    name: string,
    kind: FieldSchema['kind'],
    sql_type: string,
    schema: Partial<FieldSchema> = {},
    editable = true,
    primary = false,
): Column {
    return {
        name,
        primary,
        editable,
        generated: false,
        integer: kind === 'integer' || kind === 'flag',
        cascades: [],
        schema: {
            sql_type,
            kind,
            nullable: false,
            allow_null: false,
            allow_empty: false,
            product_target: null,
            options: [],
            min: null,
            max: null,
            max_chars: null,
            limit: null,
            ...schema,
        },
    };
}

function integer(name: string, editable = true, min = 0, max = 4294967295, primary = false) {
    const type =
        max <= 255
            ? 'tinyint unsigned'
            : max <= 2147483647
              ? 'int'
              : max <= 4294967295
                ? 'int unsigned'
                : 'bigint unsigned';
    return column(name, 'integer', type, { min: String(min), max: String(max) }, editable, primary);
}

const id = integer('id', false, 0, 4294967295, true);
const rowId = integer('id', true, 0, 4294967295, true);
const flag = (name: string, editable = true) => column(name, 'flag', 'tinyint(1)', { min: '0', max: '1' }, editable);
const text = (name: string, limit: number, editable = true, nullable = false) =>
    column(
        name,
        'text',
        'varchar(' + limit + ')',
        { limit, max_chars: limit, nullable, allow_null: nullable && editable },
        editable,
    );
const choice = (name: string, options: string[], editable = true) =>
    column(name, 'enum', "enum('" + options.join("','") + "')", { options }, editable);

export const tables = new Map<string, Table>();
function add(name: string, columns: Column[], rows: Row[], create_fields: CreateField[] = []) {
    tables.set(name, {
        name,
        columns,
        rows,
        browsable: columns.length > 0,
        maintainable: false,
        create_fields,
        deletable: create_fields.length > 0,
    });
}

function shared<T extends Record<string, string | number | boolean | null>>(
    name: string,
    source: T[],
    columns: Column[],
    aliases: Record<string, keyof T> = {},
) {
    const field = (key: string) => aliases[key] ?? key;
    tables.set(name, {
        name,
        columns,
        maintainable: true,
        browsable: true,
        create_fields: [],
        deletable: false,
        get rows() {
            return source.map((entry) =>
                Object.fromEntries(
                    columns.map(({ name, schema }) => {
                        const value = entry[field(name)];
                        const stored = typeof value === 'boolean' ? Number(value) : value;
                        return [name, stored === null || (schema.nullable && stored === '') ? null : String(stored)];
                    }),
                ),
            );
        },
        update(index, patch) {
            const entry = source[index];
            for (const [key, value] of Object.entries(patch)) {
                const property = field(key);
                const current = entry[property];
                const next =
                    typeof current === 'boolean'
                        ? value === '1'
                        : typeof current === 'number'
                          ? Number(value)
                          : (value ?? '');
                Object.assign(entry, { [property]: next });
            }
        },
    });
}

shared(
    'furniture',
    databaseContent.installed,
    [
        id,
        text('item_name', 100, false),
        text('public_name', 100),
        choice('type', ['s', 'i'], false),
        integer('width', true, 1, 255),
        integer('length', true, 1, 255),
        integer('sprite_id'),
        flag('allow_trade'),
        flag('allow_gift'),
        text('name', 100),
        text('description', 255, true, true),
    ],
    { type: 'kind' },
);
shared(
    'catalog_offers',
    databaseContent.offers,
    [
        { ...id, editable: true, cascades: ['catalog_offer_products.offer_id', 'catalog_page_offers.offer_id'] },
        text('localization_key', 100),
        integer('cost_credits'),
        integer('cost_points'),
        integer('points_type'),
        flag('enabled'),
    ],
    { localization_key: 'name', cost_credits: 'credits', cost_points: 'points' },
);
shared('catalog_pages', databaseContent.sections, [
    id,
    text('caption', 100),
    integer('position'),
    flag('visible'),
    flag('enabled'),
]);
shared('server_settings', databaseContent.settings, [
    column('key', 'text', 'varchar(128)', { limit: 128, max_chars: 128 }, false, true),
]);

add(
    'users',
    [
        rowId,
        text('username', 125),
        integer('rank'),
        integer('credits'),
        choice('gender', ['M', 'F']),
        text('motto', 127),
        flag('online'),
    ],
    Array.from({ length: 64 }, (_, i) => ({
        id: String(i + 1),
        username: ['Ada', 'Luca', 'Sasha'][i] ?? 'Guest' + (i + 1),
        rank: '1',
        credits: String(100 + 5 * i),
        gender: i % 2 ? 'M' : 'F',
        motto: ['Building a new room', 'Trading furniture', 'Welcome to the hotel'][i % 3],
        online: i === 2 ? '1' : '0',
    })),
);
add(
    'rooms',
    [
        rowId,
        text('caption', 100),
        integer('owner'),
        choice('state', ['open', 'locked', 'password']),
        integer('users_now'),
        integer('users_max', true, 1, 255),
    ],
    [
        {
            id: '1',
            caption: 'Trading lounge',
            owner: '1',
            state: 'open',
            users_now: '0',
            users_max: '25',
        },
        {
            id: '2',
            caption: 'Rooftop garden',
            owner: '3',
            state: 'open',
            users_now: '1',
            users_max: '20',
        },
    ],
);
add(
    'items',
    [
        rowId,
        integer('user_id'),
        integer('room_id'),
        integer('base_item'),
        integer('x'),
        integer('y'),
        column('z', 'decimal', 'double'),
    ],
    [
        { id: '1', user_id: '1', room_id: '1', base_item: '1', x: '2', y: '3', z: '0' },
        { id: '2', user_id: '3', room_id: '2', base_item: '2', x: '1', y: '4', z: '0.5' },
    ],
);
add('sessions', [], []);

const timestamp = '2026-12-01 09:00:00';
const samples: Record<keyof typeof rules, Row[]> = {
    bots_speech: [{ id: '1', bot_id: '1', text: 'Welcome to the hotel!' }],
    catalog_page_images: [{ page_id: '1', slot: '0', image: 'catalog_frontpage.gif' }],
    catalog_page_texts: [{ page_id: '1', slot: '0', text: 'Furnish your room.' }],
    items_youtube: [
        {
            id: '1',
            youtube_id: 'DEMOvideo01',
            title: 'Hotel tour',
            description: 'Welcome to the hotel.',
            enabled: '1',
        },
    ],
    website_ads: [{ id: '1', image: 'summer.png', created_at: timestamp, updated_at: timestamp }],
    website_rules: [
        {
            id: '1',
            category_id: '1',
            paragraph: '1.1',
            rule: 'Be kind to other players.',
            created_at: timestamp,
            updated_at: timestamp,
        },
    ],
};

for (const [name, fields] of Object.entries(rules)) {
    const create: CreateField[] = [];
    const columns = fields.map((field) => {
        const key = field.name;
        if (field.kind === 'auto') return rowId;
        if (field.kind === 'timestamp') return column(key, 'other', 'timestamp', {}, false);
        const max = field.max ?? 0;
        const primary = 'primary' in field && field.primary;
        let item: Column;
        if (field.kind === 'flag') item = flag(key);
        else if (field.kind === 'number') item = integer(key, true, key === 'slot' ? 0 : 1, max, primary);
        else if (field.kind === 'text' || field.kind === 'image' || field.kind === 'video')
            item = column(key, field.kind, 'varchar(' + max + ')', { limit: max, max_chars: max });
        else throw new Error('Unsupported database field.');
        create.push({ name: key, kind: field.kind, max, schema: item.schema });
        return item;
    });
    add(name, columns, samples[name as keyof typeof rules], create);
}

export function snapshotDatabase() {
    return structuredClone(
        new Map([...tables].filter(([, table]) => !table.update).map(([name, table]) => [name, table.rows])),
    );
}

export function restoreDatabase(snapshot: ReturnType<typeof snapshotDatabase>) {
    for (const [name, rows] of snapshot) {
        const table = tables.get(name);
        if (table && !table.update) table.rows = structuredClone(rows);
    }
}
