import { useState } from 'react';

import { NativeSelect } from '@/components/native-select';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';

import { choicesFor, type Column } from './Structure';

type Props = {
    table: string;
    columns: Column[];
    sql: string;
    onApply: (sql: string) => void;
};

const empty = { filter: '', operator: '=', value: '', sort: '', direction: 'ASC' };

export function BrowseTools({ table, columns, sql, onApply }: Props) {
    const [draft, setDraft] = useState(empty);
    const { filter, operator, value, sort, direction } = draft;
    const field = columns.find(({ name }) => name === filter);
    const choices = field ? choicesFor(field.schema) : [];
    const needsValue = operator !== 'IS NULL' && operator !== 'IS NOT NULL';
    const kind = field?.schema.kind;
    const numeric = kind === 'integer' || kind === 'decimal';
    const base = 'SELECT * FROM ' + table;
    let next = base;
    if (field) {
        next += ' WHERE ' + field.name + ' ' + operator;
        if (needsValue) next += " '" + value.replaceAll("'", "''") + "'";
    }
    if (sort) next += ' ORDER BY ' + sort + ' ' + direction;
    let error = '';
    if (new TextEncoder().encode(next).length > 4096) {
        error = 'Shorten the filter to keep the query within 4096 bytes.';
    } else if (needsValue && kind === 'integer' && !/^-?[0-9]+$/.test(value)) {
        error = 'Enter a whole number, such as 12.';
    } else if (
        needsValue &&
        kind === 'decimal' &&
        (!/^-?[0-9]+(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?$/.test(value) || !Number.isFinite(Number(value)))
    ) {
        error = 'Enter a number, such as 12.5.';
    }
    const invalid = !!error && value !== '';
    const names = columns.map(({ name }) => <option key={name}>{name}</option>);

    return (
        <form
            className="flex flex-wrap items-center gap-2 border-b px-4 py-3 max-sm:*:not-[p]:h-11"
            onSubmit={(event) => {
                event.preventDefault();
                if (sql !== next && !error) onApply(next);
            }}
        >
            <NativeSelect
                aria-label="Filter by column"
                className="flex-1 basis-36"
                value={filter}
                onChange={(event) => {
                    const name = event.target.value;
                    const selected = columns.find((column) => column.name === name);
                    const first = selected && choicesFor(selected.schema)[0];
                    setDraft({ ...draft, filter: name, operator: '=', value: first ?? '' });
                }}
            >
                <option value="">Filter by column</option>
                {names}
            </NativeSelect>
            {field && (
                <>
                    <NativeSelect
                        aria-label="Comparison"
                        className="w-32"
                        value={operator}
                        onChange={(event) => setDraft({ ...draft, operator: event.target.value })}
                    >
                        <option value="=">Equals</option>
                        <option value="!=">Not equal</option>
                        {!choices.length && (
                            <>
                                <option>&lt;</option>
                                <option>&lt;=</option>
                                <option>&gt;</option>
                                <option>&gt;=</option>
                                {!numeric && <option>LIKE</option>}
                            </>
                        )}
                        {field.schema.nullable && (
                            <>
                                <option>IS NULL</option>
                                <option>IS NOT NULL</option>
                            </>
                        )}
                    </NativeSelect>
                    {needsValue &&
                        (choices.length ? (
                            <NativeSelect
                                aria-label="Filter value"
                                className="flex-1 basis-36"
                                value={value}
                                onChange={(event) => setDraft({ ...draft, value: event.target.value })}
                            >
                                {choices.map((option) => (
                                    <option key={option} value={option}>
                                        {option || "''"}
                                    </option>
                                ))}
                            </NativeSelect>
                        ) : (
                            <Input
                                aria-label="Filter value"
                                autoComplete="off"
                                required={numeric}
                                aria-invalid={invalid}
                                aria-describedby={error ? 'filter-status' : undefined}
                                autoCapitalize="off"
                                className="flex-1 basis-36"
                                placeholder={operator === 'LIKE' ? '%text%' : 'Value'}
                                value={value}
                                onChange={(event) => setDraft({ ...draft, value: event.target.value })}
                            />
                        ))}
                </>
            )}
            <NativeSelect
                aria-label="Sort by column"
                className="flex-1 basis-36"
                value={sort}
                onChange={(event) => setDraft({ ...draft, sort: event.target.value })}
            >
                <option value="">Sort by column</option>
                {names}
            </NativeSelect>
            {sort && (
                <NativeSelect
                    aria-label="Sort direction"
                    className="w-32"
                    value={direction}
                    onChange={(event) => setDraft({ ...draft, direction: event.target.value })}
                >
                    <option value="ASC">Ascending</option>
                    <option value="DESC">Descending</option>
                </NativeSelect>
            )}
            <Button type="submit" disabled={next === sql || !!error}>
                Apply
            </Button>
            {(next !== base || sql !== base) && (
                <Button
                    type="button"
                    variant="outline"
                    onClick={() => {
                        setDraft(empty);
                        if (sql !== base) onApply(base);
                    }}
                >
                    Reset
                </Button>
            )}
            {next !== sql && (
                <p
                    id="filter-status"
                    className="flex basis-full items-center text-xs text-muted-foreground"
                    role="status"
                >
                    <span className={invalid ? 'text-destructive' : undefined}>
                        {error || 'Rows update when you choose Apply.'}
                    </span>
                </p>
            )}
        </form>
    );
}
