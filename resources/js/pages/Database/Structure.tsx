import { KeyRoundIcon } from 'lucide-react';
import { useState } from 'react';

import { Badge } from '@/components/ui/badge';
import { Input } from '@/components/ui/input';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';

import { fieldHint, type FieldSchema } from './Field';

export type Column = {
    name: string;
    primary: boolean;
    editable: boolean;
    integer: boolean;
    schema: FieldSchema;
};

export function choicesFor(schema: FieldSchema) {
    return schema.kind === 'flag' ? ['0', '1'] : schema.options;
}

export function Structure({ columns, canEdit }: { columns: Column[]; canEdit: boolean }) {
    const [search, setSearch] = useState('');
    const term = search.trim().toLowerCase();
    const visible = columns.filter(({ name, schema }) =>
        [name, schema.sql_type].some((text) => text.toLowerCase().includes(term)),
    );

    return (
        <div className="overflow-hidden rounded-b-xl [&>[data-slot=table-container]]:max-h-[55dvh]">
            <div className="flex flex-wrap items-center gap-3 p-4">
                <Input
                    type="search"
                    className="max-w-xs max-sm:h-11"
                    aria-label="Find a column or type"
                    placeholder="Find a column or type"
                    value={search}
                    onChange={(event) => setSearch(event.target.value)}
                />
                <p className="text-xs text-muted-foreground" role="status">
                    {visible.length} of {columns.length} columns in this result
                </p>
            </div>
            <Table aria-label="Column structure">
                <TableHeader className="sticky top-0 z-10 bg-muted">
                    <TableRow>
                        <TableHead>Column</TableHead>
                        <TableHead>SQL type</TableHead>
                        <TableHead>Nullable in MariaDB</TableHead>
                        <TableHead>Access</TableHead>
                        <TableHead>Choices and limits</TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>
                    {visible.map(({ name, primary, editable, schema }) => (
                        <TableRow key={name}>
                            <TableCell className="max-w-56 font-medium whitespace-normal wrap-anywhere">
                                {primary && (
                                    <KeyRoundIcon
                                        className="mr-1 inline size-3.5 text-primary"
                                        aria-label="Primary key"
                                    />
                                )}
                                {name}
                            </TableCell>
                            <TableCell className="min-w-32 font-mono text-xs whitespace-normal wrap-anywhere">
                                {schema.sql_type}
                            </TableCell>
                            <TableCell>{schema.nullable ? 'Yes' : 'No'}</TableCell>
                            <TableCell>
                                {primary && !editable ? (
                                    'Primary key'
                                ) : canEdit && editable ? (
                                    <Badge variant="secondary">Editable</Badge>
                                ) : (
                                    <span className="text-muted-foreground">Read only</span>
                                )}
                            </TableCell>
                            <TableCell className="min-w-48 text-xs whitespace-normal wrap-anywhere">
                                {choicesFor(schema).length > 0 ? (
                                    <div className="flex flex-wrap gap-1">
                                        {choicesFor(schema).map((option) => (
                                            <code
                                                key={option}
                                                className="rounded bg-muted px-1.5 py-0.5 whitespace-pre-wrap"
                                            >
                                                {option || "''"}
                                            </code>
                                        ))}
                                    </div>
                                ) : (
                                    fieldHint(schema)
                                )}
                                {canEdit && editable && schema.nullable && !schema.allow_null && (
                                    <p className="text-muted-foreground">Manager blocks NULL changes.</p>
                                )}
                            </TableCell>
                        </TableRow>
                    ))}
                </TableBody>
            </Table>
            {visible.length === 0 && <p className="p-4 text-muted-foreground">No matching columns.</p>}
        </div>
    );
}
