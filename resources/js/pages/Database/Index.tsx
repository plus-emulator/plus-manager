import { useState } from 'react';
import { useForm } from '@inertiajs/react';
import { Notice } from '@/components/hotel-editor';
import { PageHeader } from '@/components/page-header';
import { Input } from '@/components/ui/input';
import { Button } from '@/components/ui/button';
import { useCan } from '@/hooks/use-can';
import { formatBytes } from '@/lib/format';

type Table = { name: string; engine: string; rows_estimate: number; bytes: number; maintainable: boolean };
type Database = { version: string; name: string; tables: Table[] };

export default function Index({ database, problem }: { database: Database | null; problem: string | null }) {
    const [search, setSearch] = useState('');
    const can = useCan();
    const tables = database?.tables.filter((row) => row.name.toLowerCase().includes(search.toLowerCase())) ?? [];
    return (
        <>
            <PageHeader
                title="Database"
                description="Check the hotel database and refresh the statistics MariaDB uses to plan queries. Row counts are estimates."
            />
            {!database ? (
                <Notice>{problem}</Notice>
            ) : (
                <div className="grid gap-4">
                    <div className="grid gap-4 rounded-xl border bg-card p-4 text-sm shadow-xs sm:grid-cols-3">
                        <div>
                            <p className="text-muted-foreground">Database</p>
                            <p className="font-medium wrap-anywhere">{database.name}</p>
                        </div>
                        <div>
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
                                    {can('database.manage') && table.maintainable && <Actions table={table.name} />}
                                </div>
                            ))}
                        </div>
                    )}
                </div>
            )}
        </>
    );
}

function Actions({ table }: { table: string }) {
    const form = useForm({ table });
    function submit(operation: string) {
        form.transform((data) => ({ ...data, operation }));
        form.post('/database/checks', { preserveScroll: true });
    }
    return (
        <div className="flex flex-wrap gap-2">
            <Button variant="outline" disabled={form.processing} onClick={() => submit('check')}>
                Check
            </Button>
            <Button variant="outline" disabled={form.processing} onClick={() => submit('analyze')}>
                Refresh statistics
            </Button>
        </div>
    );
}
