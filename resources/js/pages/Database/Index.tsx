import { useForm, useHttp } from '@inertiajs/react';
import {
    ArrowLeftIcon,
    ChevronLeftIcon,
    ChevronRightIcon,
    CodeIcon,
    KeyRoundIcon,
    PencilIcon,
    PlayIcon,
} from 'lucide-react';
import { useState } from 'react';
import { toast } from 'sonner';

import { Notice } from '@/components/hotel-editor';
import { PageHeader } from '@/components/page-header';
import { PendingLabel } from '@/components/pending-label';
import { Alert } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { useCan } from '@/hooks/use-can';
import { formatBytes } from '@/lib/format';

import { EditCell, type Cell } from './EditCell';

type TableInfo = {
    name: string;
    engine: string;
    rows_estimate: number;
    bytes: number;
    maintainable: boolean;
    browsable: boolean;
};
type Database = { version: string; name: string; tables: TableInfo[]; browser_enabled: boolean };
type Query = { sql: string; page: number };
type Result = {
    table: string;
    columns: { name: string; editable: boolean; primary: boolean }[];
    rows: (string | null)[][];
    more: boolean;
};
type Response = { result: Result; error: null } | { result: null; error: string };

export default function Index({ database, problem }: { database: Database | null; problem: string | null }) {
    const [search, setSearch] = useState('');
    const [view, setView] = useState<'tables' | 'editor' | 'results'>('tables');
    const query = useHttp<Query, Response>({ sql: '', page: 1 });
    const can = useCan();
    const browse = can('database.browse') && database?.browser_enabled;
    const tables = database?.tables.filter((row) => row.name.toLowerCase().includes(search.toLowerCase())) ?? [];
    const editingQuery = browse && view !== 'tables';
    const result = view === 'results' ? query.response?.result : null;

    function showEditor(sql: string, page = 1) {
        setView('editor');
        query.setData({ sql, page });
        query.clearErrors();
    }

    async function run(sql: string, page = 1) {
        if (query.processing) return;
        showEditor(sql, page);
        window.scrollTo(0, 0);
        try {
            const response = await query.post('/database/queries');
            if (response?.result) setView('results');
            else if (response !== undefined) query.setError('sql', response?.error ?? 'Could not load the rows.');
        } catch {
            query.setError('sql', 'Could not load the rows. Refresh the page and check your access.');
        }
    }

    return (
        <>
            <PageHeader
                title="Database"
                description={
                    editingQuery
                        ? 'Run a read-only SELECT on one table. Sensitive columns are hidden.'
                        : 'Inspect the hotel database. Table row counts are estimates.'
                }
                actions={
                    database &&
                    browse &&
                    (editingQuery ? (
                        <Button
                            variant="outline"
                            className="max-sm:h-11"
                            disabled={query.processing}
                            onClick={() => setView('tables')}
                        >
                            <ArrowLeftIcon />
                            Back to tables
                        </Button>
                    ) : (
                        <Button className="max-sm:h-11" onClick={() => showEditor('')}>
                            <CodeIcon />
                            SQL query
                        </Button>
                    ))
                }
            />
            {!database ? (
                <Notice>{problem}</Notice>
            ) : editingQuery ? (
                <div className="grid grid-cols-1 gap-4">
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
                            value={query.data.sql}
                            onChange={(event) => showEditor(event.target.value)}
                            className="min-h-20 w-full resize-y max-sm:text-base rounded-lg border border-input bg-muted/40 p-3 font-mono outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50"
                        />
                        <div className="flex flex-wrap items-center justify-between gap-3">
                            <p className="text-sm text-muted-foreground">
                                Use WHERE, ORDER BY and LIMIT. Up to 50 rows per page.
                            </p>
                            <Button
                                className="max-sm:h-11"
                                disabled={query.processing || !query.data.sql.trim()}
                                onClick={() => run(query.data.sql)}
                            >
                                <PlayIcon />
                                <PendingLabel pending={query.processing} idle="Run query" busy="Running..." />
                            </Button>
                        </div>
                    </section>
                    {query.hasErrors && <Alert variant="destructive">{Object.values(query.errors).join(' ')}</Alert>}
                    {result && (
                        <Results
                            result={result}
                            page={query.data.page}
                            onPage={(page) => run(query.data.sql, page)}
                            onSaved={() => {
                                toast.success('Saved the change.');
                                void run(query.data.sql, query.data.page);
                            }}
                            onFailure={(message) => {
                                setView('editor');
                                query.setError('sql', message);
                            }}
                        />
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
                    <Input
                        type="search"
                        className="max-w-sm max-sm:h-11"
                        value={search}
                        onChange={(event) => setSearch(event.target.value)}
                        placeholder="Find a table"
                        aria-label="Find a table"
                    />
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
                                        {can('database.manage') && table.maintainable && <Actions table={table.name} />}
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
    result: Result;
    page: number;
    onPage: (page: number) => void;
    onSaved: () => void;
    onFailure: (message: string) => void;
};

function Results({ result, page, onPage, onSaved, onFailure }: ResultsProps) {
    const [cell, setCell] = useState<Cell | null>(null);
    const can = useCan();
    const allowEdit = can('database.edit') && result.columns.some((column) => column.editable);

    return (
        <section className="min-w-0 rounded-xl border bg-card text-sm shadow-xs">
            <div className="flex flex-wrap items-center justify-between gap-3 border-b p-4">
                <div className="grid min-w-0 gap-1">
                    <h2 className="font-semibold wrap-anywhere">{result.table}</h2>
                    <p role="status" className="text-xs text-muted-foreground tabular-nums">
                        {result.rows.length === 1 ? '1 row' : result.rows.length + ' rows'} ·{' '}
                        {allowEdit ? 'Use the pencil to edit a value.' : 'Read only'}
                    </p>
                </div>
                <nav aria-label="Query results" className="flex items-center gap-3">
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
                        disabled={!result.more}
                        aria-label="Next page"
                        onClick={() => onPage(page + 1)}
                    >
                        <ChevronRightIcon />
                    </Button>
                </nav>
            </div>
            <div className="overflow-hidden rounded-b-xl [&>[data-slot=table-container]]:max-h-[55dvh]">
                <Table aria-label={result.table}>
                    <TableHeader className="sticky top-0 z-10 bg-muted">
                        <TableRow>
                            {result.columns.map((column) => (
                                <TableHead key={column.name} scope="col">
                                    {column.primary && (
                                        <KeyRoundIcon className="mr-1 inline size-3" aria-label="Primary key" />
                                    )}
                                    {column.name}
                                </TableHead>
                            ))}
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {result.rows.map((row, index) => {
                            const keys = allowEdit ? rowKeys(result.columns, row) : null;
                            return (
                                <TableRow key={index}>
                                    {result.columns.map(({ name, editable }, i) => {
                                        const value = row[i];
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
                                                    {keys && editable && isComplete(value) && (
                                                        <Button
                                                            size="icon-sm"
                                                            variant="ghost"
                                                            className="text-muted-foreground max-sm:size-11"
                                                            aria-label={'Edit ' + name + ' in row ' + (index + 1)}
                                                            onClick={() =>
                                                                setCell({
                                                                    table: result.table,
                                                                    column: name,
                                                                    keys,
                                                                    original: value,
                                                                })
                                                            }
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
            {cell && allowEdit && (
                <EditCell cell={cell} onClose={() => setCell(null)} onSaved={onSaved} onFailure={onFailure} />
            )}
        </section>
    );
}

function Actions({ table }: { table: string }) {
    const form = useForm({ table });
    function submit(operation: string) {
        form.transform((data) => ({ ...data, operation }));
        form.post('/database/checks', { preserveScroll: true });
    }
    return (
        <>
            <Button variant="outline" disabled={form.processing} onClick={() => submit('check')}>
                Check
            </Button>
            <Button variant="outline" disabled={form.processing} onClick={() => submit('analyze')}>
                Refresh statistics
            </Button>
        </>
    );
}
