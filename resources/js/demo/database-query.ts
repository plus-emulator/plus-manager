import type { Column } from '@/pages/Database/Structure';
import type { Permission } from '@/types';
import { tables, type Row, type Table } from './database-schema';
import type { DemoRequest } from './types';

const unavailable = 'This table or column is protected or unavailable. Choose a readable column.';
const comparisons = ['=', '!=', '<=', '>=', '<', '>', 'LIKE'] as const;
type Filter =
    | { column: string; operator: (typeof comparisons)[number]; value: string }
    | { column: string; operator: 'IS NULL' | 'IS NOT NULL' };

function parse(sql: string) {
    if (new TextEncoder().encode(sql).length > 4096) throw new Error('Keep the query within 4096 bytes.');
    let rest = sql.trim();
    function take(token: string) {
        if (rest.slice(0, token.length).toUpperCase() !== token) return false;
        if (/^\w/.test(token) && /\w/.test(rest[token.length] ?? '')) return false;
        rest = rest.slice(token.length).trimStart();
        return true;
    }
    function read(pattern: RegExp, message: string) {
        const match = pattern.exec(rest);
        if (!match) throw new Error(message);
        rest = rest.slice(match[0].length).trimStart();
        return match[0];
    }
    function name() {
        return read(/^(`\w+`|\w+)/, 'Use only A-Z, a-z, digits and underscores in table and column names.').replaceAll(
            '`',
            '',
        );
    }
    function number() {
        return read(/^-?\d+(?:\.\d+)?(?=\s|$)/, 'Use a number or put text in single quotes.');
    }
    function filter(): Filter {
        const column = name();
        if (take('IS')) {
            const operator = take('NOT') ? 'IS NOT NULL' : 'IS NULL';
            if (!take('NULL')) throw new Error('Use IS NULL or IS NOT NULL.');
            return { column, operator };
        }
        const operator = comparisons.find(take);
        if (!operator) throw new Error('Use =, !=, <, >, <=, >=, LIKE, IS NULL or IS NOT NULL.');
        const value = rest.startsWith("'")
            ? read(/^'(?:[^']|'')*'/, 'Close the text with a single quote.')
                  .slice(1, -1)
                  .replaceAll("''", "'")
            : number();
        return { column, operator, value };
    }

    if (!take('SELECT')) throw new Error('Only SELECT queries are allowed.');
    const columns: string[] = [];
    if (!take('*')) {
        do {
            if (columns.length === 64) throw new Error('Select up to 64 columns.');
            columns.push(name());
        } while (take(','));
    }
    if (!take('FROM')) throw new Error('Use FROM followed by one table name.');
    const table = name();
    const filters: Filter[] = [];
    if (take('WHERE')) {
        do {
            if (filters.length === 8) throw new Error('Use up to 8 filters joined by AND.');
            filters.push(filter());
        } while (take('AND'));
    }
    let order: { column: string; descending: boolean } | undefined;
    if (take('ORDER')) {
        if (!take('BY')) throw new Error('Use ORDER BY followed by one column name.');
        order = { column: name(), descending: take('DESC') };
        if (!order.descending) take('ASC');
    }
    const limit = take('LIMIT') ? number() : '50';
    if (!/^\d+$/.test(limit) || Number(limit) < 1 || Number(limit) > 50)
        throw new Error('Use a LIMIT between 1 and 50.');
    if (rest) throw new Error('Use one SELECT with optional WHERE, ORDER BY and LIMIT clauses.');
    return { table, columns, filters, order, limit: Number(limit) };
}

function fold(value: string) {
    return value.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
}

function like(value: string, pattern: string) {
    const tokens = fold(pattern).match(/\\.|./gsu) ?? [];
    const text = Array.from(fold(value));
    let i = 0,
        j = 0,
        wildcard = -1,
        restart = 0;
    while (i < text.length) {
        const token = tokens[j];
        if (token === '%') {
            wildcard = ++j;
            restart = i;
        } else if (
            token === '_' ||
            (token?.startsWith('\\') && token.length > 1 ? token.slice(1) : token) === text[i]
        ) {
            i++;
            j++;
        } else if (wildcard >= 0) {
            i = ++restart;
            j = wildcard;
        } else {
            return false;
        }
    }
    return tokens.slice(j).every((token) => token === '%');
}

function compare(column: Column, a: string | null, b: string | null) {
    if (a === b) return 0;
    if (a === null) return -1;
    if (b === null) return 1;
    if (column.integer && /^-?\d+$/.test(a) && /^-?\d+$/.test(b)) return Number(BigInt(a) - BigInt(b));
    if (column.integer || column.schema.kind === 'decimal') return Number(a) - Number(b);
    return fold(a).trimEnd().localeCompare(fold(b).trimEnd());
}

function matches(column: Column, filter: Filter, value: string | null) {
    if (!('value' in filter)) return filter.operator === 'IS NULL' ? value === null : value !== null;
    if (value === null) return false;
    if (filter.operator === 'LIKE') return like(value, filter.value);
    const diff = compare(column, value, filter.value);
    switch (filter.operator) {
        case '=':
            return diff === 0;
        case '!=':
            return diff !== 0;
        case '<':
            return diff < 0;
        case '>':
            return diff > 0;
        case '<=':
            return diff <= 0;
        case '>=':
            return diff >= 0;
    }
}

function cell(value: string | null) {
    if (value === null || value.length <= 512) return value;
    const chars = Array.from(value);
    return chars.length <= 512 ? value : chars.slice(0, 512).join('') + '…';
}

type Can = (permission: Permission) => boolean;
type Order = { column: string; descending: boolean };

function readable(table: Table, projection: Column[], can: Can) {
    const keys = table.columns.filter((field) => field.primary);
    const editable = can('database.edit') && keys.length > 0 && keys.every((key) => projection.includes(key));
    return projection.map((field) =>
        editable ? field : { ...field, editable: false, schema: { ...field.schema, allow_null: false } },
    );
}

function online(table: Table, row: Row) {
    return table.name === 'users' && row.online !== '0';
}

function select(sql: string, page: number, can: Can, header: Order | null) {
    if (!can('database.view') || !can('database.browse')) throw new Error(unavailable);
    if (!can('database.query') && !/^SELECT \* FROM \w+$/.test(sql)) throw new Error('You cannot run this query.');
    const query = parse(sql);
    if (!Number.isInteger(page) || page < 1 || page > 10000) throw new Error('Choose a page from 1 to 10000.');
    const table = tables.get(query.table.toLowerCase());
    if (!table?.browsable) throw new Error(unavailable);
    const column = (name: string) => {
        const field = table.columns.find((entry) => entry.name === name);
        if (!field) throw new Error(unavailable);
        return field;
    };
    const projection = query.columns.length ? query.columns.map(column) : table.columns;
    if (new Set(projection).size !== projection.length) throw new Error('Choose each column once.');
    const keys = table.columns.filter((field) => field.primary);
    const filters = query.filters.map((filter) => ({ field: column(filter.column), filter }));
    const requested = header ?? query.order ?? null;
    const sort = requested ? column(requested.column) : null;
    function order(a: Row, b: Row) {
        if (sort) {
            const left = a[sort.name];
            const right = b[sort.name];
            const diff =
                sort.schema.kind === 'enum' && left !== null && right !== null
                    ? sort.schema.options.indexOf(left) - sort.schema.options.indexOf(right)
                    : compare(sort, left, right);
            if (diff) return requested?.descending ? -diff : diff;
        }
        for (const key of keys) {
            const diff = compare(key, a[key.name], b[key.name]);
            if (diff) return diff;
        }
        return 0;
    }
    const rows = table.rows
        .filter((row) => filters.every(({ field, filter }) => matches(field, filter, row[field.name])))
        .sort(order);
    const end = page * query.limit;
    const visible = rows.slice(end - query.limit, end);
    return {
        table: table.name,
        columns: readable(table, projection, can),
        online_rows: visible.flatMap((row, i) => (online(table, row) ? [i] : [])),
        rows: visible.map((row) => projection.map(({ name }) => cell(row[name]))),
        more: rows.length > end,
        order: requested ?? (keys.length ? { column: keys[0].name, descending: false } : null),
        create_fields: can('database.create') ? table.create_fields : [],
        deletable: can('database.delete') && table.deletable && projection.length === table.columns.length,
    };
}

function wholeRow(table: string | null, keys: string | null, can: Can) {
    if (!can('database.view') || !can('database.browse')) throw new Error(unavailable);
    const target = tables.get(table ?? '');
    const wanted: unknown = JSON.parse(keys ?? 'null');
    if (!target?.browsable || typeof wanted !== 'object' || wanted === null) throw new Error(unavailable);
    const names = target.columns.filter((field) => field.primary).map((field) => field.name);
    const values = new Map(Object.entries(wanted));
    if (!names.length || values.size !== names.length) throw new Error(unavailable);
    const row = target.rows.find((entry) => names.every((name) => entry[name] === values.get(name)));
    return {
        table: target.name,
        columns: readable(target, target.columns, can),
        online_rows: row && online(target, row) ? [0] : [],
        rows: row ? [target.columns.map(({ name }) => row[name])] : [],
        more: false,
        order: null,
        create_fields: [],
        deletable: false,
    };
}

export function readRow({ query }: DemoRequest, can: Can) {
    try {
        return { result: wholeRow(query.get('table'), query.get('keys'), can), error: null };
    } catch {
        return { result: null, error: unavailable };
    }
}

export function queryDatabase({ data }: DemoRequest, can: Can) {
    const header = typeof data.sort === 'string' ? { column: data.sort, descending: data.descending === true } : null;
    try {
        const sql = typeof data.sql === 'string' ? data.sql : '';
        return { result: select(sql, Number(data.page), can, header), error: null };
    } catch (error) {
        return { result: null, error: error instanceof Error ? error.message : unavailable };
    }
}
