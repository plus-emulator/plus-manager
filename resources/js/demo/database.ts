import type { ComponentProps } from 'react';
import { fieldError } from '@/pages/Database/Field';
import type Database from '@/pages/Database/Index';
import type { Permission } from '@/types';
import { tables, type Row, type Table } from './database-schema';
import type { DemoPage, DemoRequest } from './types';

export { restoreDatabase, snapshotDatabase } from './database-schema';

type Can = (permission: Permission) => boolean;
const unavailable = 'This table or column is protected or unavailable.';
const conflict = 'This row has changed. Reload the table and try again.';

export function database({ path, method, data }: DemoRequest, can: Can): DemoPage | undefined {
    if (!(path === '/database' && method === 'get') && !(path === '/database/checks' && method === 'post')) return;
    if (!can('database.view')) return;
    const database: NonNullable<ComponentProps<typeof Database>['database']> = {
        name: 'plus',
        version: '11.8.3-MariaDB',
        browser_enabled: true,
        tables: Array.from(tables.values(), ({ name, rows, maintainable, browsable, deletable }) => ({
            name,
            engine: 'InnoDB',
            rows_estimate: rows.length,
            bytes: Math.max(1, Math.ceil(rows.length / 16)) * 16384,
            maintainable,
            browsable,
            row_actions: deletable,
        })),
    };
    const page = {
        component: 'Database/Index',
        url: '/database',
        props: { database, problem: null },
    };
    if (method === 'get') return page;
    const target = database.tables.find((table) => table.name === data.table && table.maintainable);
    if (!target) return { ...page, errors: { table: 'Choose a supported table.' } };
    if (data.operation === 'check' && can('database.manage'))
        return { ...page, status: 'Checked ' + target.name + '. No issues found.' };
    if (data.operation === 'analyze' && can('database.analyze'))
        return { ...page, status: 'Refreshed statistics for ' + target.name + '.' };
    return { ...page, errors: { operation: 'Choose an available database operation.' } };
}

function parse(input: unknown): unknown {
    if (typeof input !== 'string') return;
    try {
        return JSON.parse(input);
    } catch {
        return;
    }
}

function isRow(value: unknown): value is Row {
    return (
        typeof value === 'object' &&
        value !== null &&
        !Array.isArray(value) &&
        Object.values(value).every((item) => item === null || typeof item === 'string')
    );
}

function primary(table: Table) {
    return table.columns
        .filter((c) => c.primary)
        .map((c) => c.name)
        .sort();
}

function active(table: string, row: Row) {
    if (table === 'users') return row.online !== '0';
    if (table === 'rooms') return row.users_now !== '0';
    if (table === 'items')
        return (
            tables.get('users')?.rows.some((user) => user.id === row.user_id && user.online !== '0') ||
            tables.get('rooms')?.rows.some((room) => room.id === row.room_id && room.users_now !== '0')
        );
    return false;
}

function edit(table: Table, data: DemoRequest['data']) {
    const keys = parse(data.keys);
    const changes = parse(data.changes);
    const names = primary(table);
    if (
        data.confirmation !== table.name ||
        !isRow(keys) ||
        !names.length ||
        names.length !== Object.keys(keys).length ||
        !Array.isArray(changes) ||
        !changes.length ||
        changes.length > 64
    )
        return unavailable;
    const rows = table.rows;
    const index = rows.findIndex((row) => names.every((name) => row[name] === keys[name]));
    const row = rows[index];
    if (!row) return conflict;
    if (active(table.name, row)) return 'Wait for the player to log out or for the room to empty.';
    const patch: Row = {};
    for (const change of changes) {
        if (!isRow(change)) return unavailable;
        const { column, original, value } = change;
        const field = table.columns.find((c) => c.name === column);
        if (!column || !field?.editable || Object.hasOwn(patch, column) || original === value || value === undefined)
            return unavailable;
        if (row[column] !== original) return conflict;
        if (original === null && !field.schema.allow_null) return unavailable;
        const error = fieldError(field.schema, value);
        if (error) return error;
        if (field.schema.kind === 'decimal' && !Number.isFinite(Number(value))) return 'Enter a finite number.';
        patch[column] = value;
    }
    const moved = { ...row, ...patch };
    if (rows.some((other, at) => at !== index && names.every((name) => other[name] === moved[name])))
        return 'MariaDB did not accept the change: Duplicate entry for key PRIMARY. Nothing was saved.';
    if ('updated_at' in row) patch.updated_at = timestamp();
    if (table.update) table.update(index, patch);
    else Object.assign(row, patch);
    return null;
}

function timestamp() {
    return new Date().toISOString().slice(0, 19).replace('T', ' ');
}

function create(table: Table, values: Row, confirmation: unknown) {
    if (
        confirmation !== 'CREATE ' + table.name ||
        !table.create_fields.length ||
        Object.keys(values).length !== table.create_fields.length
    )
        return unavailable;
    const row: Row = {};
    for (const field of table.create_fields) {
        const value = values[field.name];
        if (typeof value !== 'string') return unavailable;
        const error = fieldError(field.schema, value);
        if (error) return error;
        row[field.name] = value;
    }
    const names = primary(table);
    if (names.includes('id')) row.id = String(table.rows.reduce((max, item) => Math.max(max, Number(item.id)), 0) + 1);
    if (table.columns.some((c) => c.name === 'created_at')) row.created_at = row.updated_at = timestamp();
    if (table.rows.some((item) => names.every((name) => row[name] === item[name])))
        return 'A row with this key already exists.';
    table.rows.push(row);
    return null;
}

function remove(table: Table, values: Row, confirmation: unknown) {
    const target = primary(table)
        .map((name) => name + '=' + values[name])
        .join(', ');
    if (
        !table.deletable ||
        confirmation !== 'DELETE ' + table.name + ' ' + target ||
        Object.keys(values).length !== table.columns.length
    )
        return unavailable;
    const index = table.rows.findIndex((row) => table.columns.every((c) => row[c.name] === values[c.name]));
    if (index === -1) return conflict;
    table.rows.splice(index, 1);
    return null;
}

export function changeRow({ method, data }: DemoRequest, can: Can): { error: string | null } {
    const table = typeof data.table === 'string' ? tables.get(data.table) : undefined;
    if (!table?.browsable || !can('database.view') || !can('database.browse')) return { error: unavailable };
    if (method === 'put' && can('database.edit')) return { error: edit(table, data) };
    const values = parse(data.values);
    if (isRow(values)) {
        if (method === 'post' && can('database.create')) return { error: create(table, values, data.confirmation) };
        if (method === 'delete' && can('database.delete')) return { error: remove(table, values, data.confirmation) };
    }
    return { error: unavailable };
}
