import { Tabs } from '@base-ui/react/tabs';
import { useForm, useHttp } from '@inertiajs/react';
import {
    ArrowLeftIcon,
    ChevronLeftIcon,
    ChevronRightIcon,
    CodeIcon,
    KeyRoundIcon,
    PencilIcon,
    PlayIcon,
    PlusIcon,
    RefreshCwIcon,
    Trash2Icon,
} from 'lucide-react';
import { useRef, useState } from 'react';
import { toast } from 'sonner';

import { Notice } from '@/components/hotel-editor';
import { PageHeader } from '@/components/page-header';
import { PendingLabel } from '@/components/pending-label';
import { Alert } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { useCan } from '@/hooks/use-can';
import { formatBytes } from '@/lib/format';

import { BrowseTools } from './BrowseTools';
import { ChangeRow, type CreateField, type RowAction } from './ChangeRow';
import { EditRow, type EditAction, type EditableField } from './EditRow';
import { SqlPreview, type Preview } from './SqlPreview';
import { Structure, type Column } from './Structure';

type TableInfo = {
    name: string;
    engine: string;
    rows_estimate: number;
    bytes: number;
    maintainable: boolean;
    browsable: boolean;
    row_actions: boolean;
};
type Database = { version: string; name: string; tables: TableInfo[]; browser_enabled: boolean };
type Query = { sql: string; page: number };
type Result = {
    preview: Preview | null;
    table: string;
    columns: Column[];
    rows: (string | null)[][];
    online_rows: number[];
    more: boolean;
    create_fields: CreateField[];
    deletable: boolean;
};
type Response = { result: Result; error: null } | { result: null; error: string };

export default function Index({ database, problem }: { database: Database | null; problem: string | null }) {
    const tableScroll = useRef(0);
    const [search, setSearch] = useState('');
    const [rowActionsOnly, setRowActionsOnly] = useState(false);
    const [view, setView] = useState<'tables' | 'editor' | 'results'>('tables');
    const [manual, setManual] = useState(false);
    const [draft, setDraft] = useState('');
    const query = useHttp<Query, Response>({ sql: '', page: 1 });
    const can = useCan();
    const browse = can('database.browse') && database?.browser_enabled;
    const allowQuery = browse && can('database.query');
    const writes =
        import.meta.env.MODE === 'demo'
            ? []
            : [
                  can('database.create') && 'INSERT',
                  can('database.edit') && 'UPDATE',
                  can('database.delete') && 'DELETE',
              ].filter(Boolean);
    const check = can('database.manage');
    const analyze = can('database.analyze');
    const allowRows = browse && (can('database.create') || can('database.delete'));
    const tables =
        database?.tables.filter(
            (row) =>
                (!allowRows || !rowActionsOnly || row.row_actions) &&
                row.name.toLowerCase().includes(search.toLowerCase()),
        ) ?? [];
    const browsing = browse && view !== 'tables';
    const result = view === 'results' ? query.response?.result : null;

    function queryFailed(message: string) {
        setView('editor');
        query.setError('sql', message);
    }

    function backToTables() {
        setView('tables');
        requestAnimationFrame(() => window.scrollTo(0, tableScroll.current));
    }

    function editBrowseSql() {
        if (draft && draft !== query.data.sql && !window.confirm('Replace your SQL draft with this query?')) return;
        showEditor(query.data.sql);
    }

    function showEditor(sql: string) {
        if (view === 'tables') tableScroll.current = window.scrollY;
        setView('editor');
        setManual(true);
        setDraft(sql);
        query.clearErrors();
    }

    async function run(sql: string, page = 1) {
        if (query.processing) return;
        if (view === 'tables') {
            setView('editor');
            setManual(false);
            tableScroll.current = window.scrollY;
            window.scrollTo(0, 0);
        }
        query.setData({ sql, page });
        query.clearErrors();
        try {
            const response = await query.post('/database/queries');
            if (response?.result) setView('results');
            else {
                setView('editor');
                if (response !== undefined) query.setError('sql', response?.error ?? 'Could not load the rows.');
            }
        } catch {
            queryFailed('Could not run the query. Refresh the page and check your access.');
        }
    }

    return (
        <>
            <PageHeader
                title="Database"
                description={
                    !browsing
                        ? 'Inspect the hotel database. Table row counts are estimates.'
                        : manual && allowQuery
                          ? writes.length
                              ? 'Run SELECT or review one row with ' + writes.join(', ') + '.'
                              : 'Run a read-only SELECT on one table. Sensitive columns are hidden.'
                          : 'Browse approved columns. Up to 50 rows per page.'
                }
                actions={
                    database &&
                    browse &&
                    (browsing ? (
                        <Button
                            variant="outline"
                            className="max-sm:h-11"
                            disabled={query.processing}
                            onClick={backToTables}
                        >
                            <ArrowLeftIcon />
                            Back to tables
                        </Button>
                    ) : (
                        allowQuery && (
                            <Button className="max-sm:h-11" onClick={() => showEditor(draft)}>
                                <CodeIcon />
                                SQL query
                            </Button>
                        )
                    ))
                }
            />
            {!database ? (
                <Notice>{problem}</Notice>
            ) : browsing ? (
                <div className="grid grid-cols-1 gap-4">
                    {manual && allowQuery ? (
                        <section className="grid gap-3 rounded-xl border bg-card p-4 text-sm shadow-xs">
                            <label htmlFor="sql" className="font-medium">
                                SQL query
                            </label>
                            <textarea
                                id="sql"
                                rows={3}
                                autoComplete="off"
                                autoCapitalize="off"
                                spellCheck={false}
                                readOnly={query.processing}
                                placeholder="SELECT * FROM furniture ORDER BY id DESC LIMIT 10"
                                value={draft}
                                onChange={(event) => showEditor(event.target.value)}
                                className="min-h-20 w-full resize-y max-sm:text-base rounded-lg border border-input bg-muted/40 p-3 font-mono outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50"
                            />
                            <div className="flex flex-wrap items-center justify-between gap-3">
                                <p className="text-sm text-muted-foreground">
                                    {writes.length
                                        ? 'Use the full primary key after WHERE for UPDATE or DELETE. Changes need your password.'
                                        : 'Use WHERE, ORDER BY and LIMIT. Up to 50 rows per page.'}
                                </p>
                                <Button
                                    className="max-sm:h-11"
                                    disabled={query.processing || !draft.trim()}
                                    onClick={() => run(draft)}
                                >
                                    <PlayIcon />
                                    <PendingLabel pending={query.processing} idle="Run query" busy="Running..." />
                                </Button>
                            </div>
                        </section>
                    ) : (
                        !result && query.processing && <Notice>Loading rows...</Notice>
                    )}
                    {query.hasErrors && <Alert variant="destructive">{Object.values(query.errors).join(' ')}</Alert>}
                    {query.hasErrors && !manual && allowQuery && (
                        <Button variant="outline" className="justify-self-start max-sm:h-11" onClick={editBrowseSql}>
                            <CodeIcon /> Edit SQL
                        </Button>
                    )}
                    {result?.preview ? (
                        <SqlPreview
                            table={result.table}
                            columns={result.columns}
                            create_fields={result.create_fields}
                            rows={result.rows}
                            preview={result.preview}
                            onClose={() => setView('editor')}
                            onSaved={() => {
                                setView('editor');
                                setDraft('');
                                toast.success('Saved the change to ' + result.table + '.');
                            }}
                            onFailure={queryFailed}
                        />
                    ) : (
                        result && (
                            <Results
                                refreshing={query.processing}
                                result={result}
                                page={query.data.page}
                                browse={
                                    !manual && allowQuery
                                        ? { sql: query.data.sql, onApply: run, onSql: editBrowseSql }
                                        : undefined
                                }
                                onPage={(page) => run(query.data.sql, page)}
                                onSaved={(message, page) => {
                                    toast.success(message);
                                    void run(query.data.sql, page);
                                }}
                                onFailure={queryFailed}
                            />
                        )
                    )}
                </div>
            ) : (
                <div className="grid grid-cols-1 gap-4">
                    <div className="grid grid-cols-2 gap-4 rounded-xl border bg-card p-4 text-sm shadow-xs sm:grid-cols-3">
                        <div>
                            <p className="text-muted-foreground">Database</p>
                            <p className="font-medium wrap-anywhere">{database.name}</p>
                        </div>
                        <div className="max-sm:order-last max-sm:col-span-2">
                            <p className="text-muted-foreground">MariaDB</p>
                            <p className="font-medium wrap-anywhere">{database.version}</p>
                        </div>
                        <div>
                            <p className="text-muted-foreground">{database.tables.length} tables</p>
                            <p className="font-medium">
                                {formatBytes(database.tables.reduce((total, row) => total + row.bytes, 0))}
                            </p>
                        </div>
                    </div>
                    {!database.browser_enabled && can('database.browse') && (
                        <Notice>
                            Set up BROWSER_DATABASE_URL to list every hotel table and browse approved columns.
                        </Notice>
                    )}
                    <div className="flex flex-wrap items-center gap-x-5 gap-y-2">
                        <Input
                            type="search"
                            className="max-w-sm max-sm:h-11"
                            value={search}
                            onChange={(event) => setSearch(event.target.value)}
                            placeholder="Find a table"
                            aria-label="Find a table"
                        />
                        {allowRows && (
                            <label className="flex min-h-11 items-center gap-2 text-sm">
                                <Checkbox checked={rowActionsOnly} onCheckedChange={setRowActionsOnly} />
                                Row actions
                            </label>
                        )}
                    </div>
                    {tables.length === 0 ? (
                        <Notice>No matching tables.</Notice>
                    ) : (
                        <div className="divide-y rounded-xl border bg-card px-4 text-sm shadow-xs">
                            {tables.map((table) => (
                                <div
                                    key={table.name}
                                    className="flex flex-wrap items-center justify-between gap-3 py-3"
                                >
                                    <div className="grid min-w-0 gap-1">
                                        <span className="font-medium wrap-anywhere">{table.name}</span>
                                        <span className="text-xs text-muted-foreground tabular-nums">
                                            {table.engine} · {table.rows_estimate.toLocaleString()} rows ·{' '}
                                            {formatBytes(table.bytes)}
                                        </span>
                                    </div>
                                    <div className="flex flex-wrap gap-2 empty:hidden max-sm:*:min-h-11">
                                        {table.maintainable && (check || analyze) && (
                                            <Actions table={table.name} check={check} analyze={analyze} />
                                        )}
                                        {browse && !table.browsable && (
                                            <span className="self-center text-xs text-muted-foreground">Protected</span>
                                        )}
                                        {browse && table.browsable && (
                                            <Button
                                                variant="outline"
                                                aria-label={'Browse ' + table.name}
                                                onClick={() => run('SELECT * FROM ' + table.name)}
                                            >
                                                Browse
                                            </Button>
                                        )}
                                    </div>
                                </div>
                            ))}
                        </div>
                    )}
                </div>
            )}
        </>
    );
}

function isComplete(value: string | null): value is string {
    return value !== null && !value.endsWith('…') && Array.from(value).length <= 512;
}

function rowKeys(columns: Result['columns'], row: Result['rows'][number]) {
    const keys: [string, string][] = [];
    for (const [index, column] of columns.entries()) {
        if (!column.primary) continue;
        const value = row[index];
        if (!isComplete(value)) return null;
        keys.push([column.name, value]);
    }
    return keys.length ? Object.fromEntries(keys) : null;
}

type ResultsProps = {
    browse?: { sql: string; onApply: (sql: string) => void; onSql: () => void };
    refreshing: boolean;
    result: Result;
    page: number;
    onPage: (page: number) => void;
    onSaved: (message: string, page: number) => void;
    onFailure: (message: string) => void;
};

function Results({ browse, refreshing, result, page, onPage, onSaved, onFailure }: ResultsProps) {
    const [action, setAction] = useState<RowAction | EditAction | null>(null);
    const can = useCan();
    const allowCreate = can('database.create') && result.create_fields.length > 0;
    const allowDelete = can('database.delete') && result.deletable;
    const canEdit = can('database.edit');
    const online = new Set(result.online_rows);
    const rows = result.rows.map((row, rowIndex) => {
        const keys = canEdit || allowDelete ? rowKeys(result.columns, row) : null;
        const cells = new Map<number, EditableField>();
        if (canEdit && keys && !online.has(rowIndex)) {
            result.columns.forEach(({ name, editable, schema }, index) => {
                const original = row[index];
                if (editable && (original === null ? schema.allow_null : isComplete(original))) {
                    cells.set(index, { column: name, original, schema });
                }
            });
        }
        function edit(focus?: string) {
            if (keys && cells.size) setAction({ kind: 'edit', keys, fields: Array.from(cells.values()), focus });
        }
        return { row, keys, cells, edit };
    });
    const allowEdit = rows.some(({ cells }) => cells.size > 0);
    const showActions = allowEdit || allowDelete || (canEdit && online.size > 0);

    function saved(message: string, nextPage = page) {
        setAction(null);
        onSaved(message, nextPage);
    }

    return (
        <section
            inert={refreshing}
            aria-busy={refreshing}
            className="min-w-0 rounded-xl border bg-card text-sm shadow-xs"
        >
            <div className="flex flex-wrap items-center justify-between gap-3 border-b p-4">
                <div className="grid min-w-0 gap-1">
                    <h2 className="font-semibold wrap-anywhere">{result.table}</h2>
                    <p role="status" className="text-xs text-muted-foreground tabular-nums">
                        {result.rows.length === 1 ? '1 row' : result.rows.length + ' rows'}
                        {' · '}
                        {result.columns.length === 1 ? '1 column' : result.columns.length + ' columns'}
                        {!allowCreate &&
                            !allowDelete &&
                            !(canEdit && result.columns.some(({ editable }) => editable)) &&
                            ' · Read only'}
                    </p>
                    {canEdit && online.size > 0 && (
                        <p className="text-sm text-muted-foreground">
                            Wait for online players to log out, then refresh to edit their rows.
                        </p>
                    )}
                    {!allowEdit && rows.length > online.size && (
                        <p className="max-w-prose text-sm text-muted-foreground">
                            {canEdit
                                ? 'Editing needs the full primary key and a complete, editable value. Check Structure for column access.'
                                : 'Your account does not have permission to edit values.'}
                        </p>
                    )}
                </div>
                <div className="flex flex-wrap items-center gap-3">
                    {browse && (
                        <Button variant="outline" className="max-sm:h-11" onClick={browse.onSql}>
                            <CodeIcon /> Edit SQL
                        </Button>
                    )}
                    {allowCreate && (
                        <Button
                            className="max-sm:h-11"
                            onClick={() => setAction({ kind: 'create', fields: result.create_fields })}
                        >
                            <PlusIcon /> Create row
                        </Button>
                    )}
                    <nav aria-label="Query results" className="flex items-center gap-3">
                        <Button
                            size="icon"
                            className="max-sm:size-11"
                            variant="outline"
                            aria-label="Refresh rows"
                            onClick={() => onPage(page)}
                        >
                            <RefreshCwIcon className={refreshing ? 'animate-spin' : undefined} />
                        </Button>
                        <Button
                            size="icon"
                            className="max-sm:size-11"
                            variant="outline"
                            disabled={page === 1}
                            aria-label="Previous page"
                            onClick={() => onPage(page - 1)}
                        >
                            <ChevronLeftIcon />
                        </Button>
                        <span className="tabular-nums">Page {page}</span>
                        <Button
                            size="icon"
                            className="max-sm:size-11"
                            variant="outline"
                            disabled={!result.more || page >= 10000}
                            aria-label="Next page"
                            onClick={() => onPage(page + 1)}
                        >
                            <ChevronRightIcon />
                        </Button>
                    </nav>
                </div>
            </div>
            <Tabs.Root defaultValue="data">
                <Tabs.List
                    aria-label="Result view"
                    className="flex gap-5 border-b px-4 font-medium text-muted-foreground *:min-h-11 *:border-b-2 *:border-transparent *:px-1 *:hover:text-foreground *:data-active:border-primary *:data-active:text-primary"
                >
                    <Tabs.Tab value="data">Data</Tabs.Tab>
                    <Tabs.Tab value="structure">Structure</Tabs.Tab>
                </Tabs.List>
                <Tabs.Panel value="structure" keepMounted>
                    <Structure columns={result.columns} canEdit={canEdit} />
                </Tabs.Panel>
                <Tabs.Panel value="data" keepMounted>
                    {browse && (
                        <BrowseTools
                            table={result.table}
                            columns={result.columns}
                            sql={browse.sql}
                            onApply={browse.onApply}
                        />
                    )}
                    <div className="overflow-hidden rounded-b-xl [&>[data-slot=table-container]]:max-h-[55dvh]">
                        <Table aria-label={result.table}>
                            <TableHeader className="sticky top-0 z-10 bg-muted">
                                <TableRow>
                                    {showActions && (
                                        <TableHead className="bg-muted sm:sticky sm:left-0" scope="col">
                                            Actions
                                        </TableHead>
                                    )}
                                    {result.columns.map((column) => (
                                        <TableHead key={column.name} scope="col">
                                            {column.primary && (
                                                <KeyRoundIcon
                                                    className="mr-1 inline size-3 text-primary"
                                                    aria-label="Primary key"
                                                />
                                            )}
                                            {column.name}
                                        </TableHead>
                                    ))}
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {rows.map(({ row, keys, cells, edit }, index) => {
                                    const complete =
                                        allowDelete &&
                                        keys &&
                                        row.every((value) => value === null || isComplete(value));
                                    return (
                                        <TableRow key={index}>
                                            {showActions && (
                                                <TableCell className="w-px bg-card sm:sticky sm:left-0">
                                                    <div className="flex items-center gap-2">
                                                        {online.has(index) && (
                                                            <span className="text-xs font-medium text-muted-foreground">
                                                                Online
                                                            </span>
                                                        )}
                                                        {cells.size > 0 && (
                                                            <Button
                                                                variant="outline"
                                                                aria-label={'Edit row ' + (index + 1)}
                                                                className="max-sm:h-11"
                                                                onClick={() => edit()}
                                                            >
                                                                Edit row
                                                            </Button>
                                                        )}
                                                        {complete && (
                                                            <Button
                                                                variant="ghost"
                                                                size="icon-sm"
                                                                className="text-destructive max-sm:size-11"
                                                                aria-label={'Delete row ' + (index + 1)}
                                                                onClick={() =>
                                                                    setAction({
                                                                        kind: 'delete',
                                                                        keys,
                                                                        values: Object.fromEntries(
                                                                            result.columns.map(({ name }, i) => [
                                                                                name,
                                                                                row[i],
                                                                            ]),
                                                                        ),
                                                                    })
                                                                }
                                                            >
                                                                <Trash2Icon />
                                                            </Button>
                                                        )}
                                                        {!online.has(index) && !complete && !cells.size && (
                                                            <span className="text-xs text-muted-foreground">
                                                                Incomplete row
                                                            </span>
                                                        )}
                                                    </div>
                                                </TableCell>
                                            )}
                                            {result.columns.map(({ name }, i) => {
                                                const value = row[i];
                                                const cell = cells.get(i);
                                                return (
                                                    <TableCell key={name}>
                                                        <div className="flex items-center gap-2">
                                                            <span className="w-max max-w-72 font-mono text-xs whitespace-pre-wrap wrap-anywhere">
                                                                {value === null || value === '' ? (
                                                                    <em className="text-muted-foreground">
                                                                        {value === null ? 'NULL' : 'Empty'}
                                                                    </em>
                                                                ) : (
                                                                    value
                                                                )}
                                                            </span>
                                                            {cell && (
                                                                <Button
                                                                    size="icon-sm"
                                                                    variant="ghost"
                                                                    className="text-muted-foreground max-sm:size-11"
                                                                    aria-label={
                                                                        'Edit ' + name + ' in row ' + (index + 1)
                                                                    }
                                                                    onClick={() => edit(name)}
                                                                >
                                                                    <PencilIcon />
                                                                </Button>
                                                            )}
                                                        </div>
                                                    </TableCell>
                                                );
                                            })}
                                        </TableRow>
                                    );
                                })}
                            </TableBody>
                        </Table>
                    </div>
                    {!result.rows.length && <p className="p-4 text-muted-foreground">No matching rows.</p>}
                </Tabs.Panel>
            </Tabs.Root>
            {action?.kind === 'edit' && allowEdit && (
                <EditRow
                    table={result.table}
                    action={action}
                    onClose={() => setAction(null)}
                    onSaved={() => saved('Saved the row.')}
                    onFailure={onFailure}
                />
            )}
            {action && ((action.kind === 'create' && allowCreate) || (action.kind === 'delete' && allowDelete)) && (
                <ChangeRow
                    table={result.table}
                    action={action}
                    onClose={() => setAction(null)}
                    onSaved={() =>
                        action.kind === 'create'
                            ? saved('Created the row.')
                            : saved('Deleted the row.', result.rows.length === 1 && page > 1 ? page - 1 : page)
                    }
                    onFailure={onFailure}
                />
            )}
        </section>
    );
}

function Actions({ table, check, analyze }: { table: string; check: boolean; analyze: boolean }) {
    const form = useForm({ table });
    function submit(operation: string) {
        form.transform((data) => ({ ...data, operation }));
        form.post('/database/checks', { preserveScroll: true });
    }
    return (
        <>
            {check && (
                <Button variant="outline" disabled={form.processing} onClick={() => submit('check')}>
                    Check
                </Button>
            )}
            {analyze && (
                <Button variant="outline" disabled={form.processing} onClick={() => submit('analyze')}>
                    Refresh statistics
                </Button>
            )}
        </>
    );
}
