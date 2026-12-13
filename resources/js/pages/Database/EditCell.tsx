import { useState } from 'react';

import { ChangeDialog, type ChangeHandlers } from './ChangeDialog';

export type Cell = {
    table: string;
    column: string;
    keys: Record<string, string>;
    original: string;
};

export function EditCell({ cell, ...handlers }: ChangeHandlers & { cell: Cell }) {
    const [value, setValue] = useState(cell.original);
    const target = cell.table + '.' + cell.column;
    const length = Array.from(value).length;
    const valid = value.trim().length > 0 && value.trim() === value && length <= 512 && !/[<>]/.test(value);
    const details = (
        <>
            <div className="grid gap-1">
                <p className="font-medium">Row key</p>
                {Object.entries(cell.keys).map(([name, key]) => (
                    <code key={name} className="whitespace-pre-wrap">
                        {name} = {JSON.stringify(key)}
                    </code>
                ))}
            </div>
            <div className="grid gap-1.5">
                <p className="font-medium">Current value</p>
                <code className="rounded-lg bg-muted p-3 whitespace-pre-wrap">{JSON.stringify(cell.original)}</code>
            </div>
        </>
    );

    return (
        <ChangeDialog
            {...handlers}
            kind="edit"
            target={target}
            payload={{ ...cell, keys: JSON.stringify(cell.keys), value }}
            valid={valid && value !== cell.original}
            description={
                <>
                    Change one value in <code className="text-foreground">{target}</code>.
                </>
            }
            editor={
                <>
                    {details}
                    <label className="grid gap-1.5">
                        <span className="flex items-center justify-between font-medium">
                            New value
                            <span className="text-xs text-muted-foreground tabular-nums">{length}/512</span>
                        </span>
                        {!valid && (
                            <span className="text-sm text-destructive">
                                Use 1 to 512 characters with no angle brackets or extra spaces at either end.
                            </span>
                        )}
                        <textarea
                            autoComplete="off"
                            autoCapitalize="off"
                            spellCheck={false}
                            rows={3}
                            value={value}
                            aria-invalid={length > 512}
                            className="w-full resize-y max-sm:text-base rounded-lg border border-input p-3 font-mono outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 aria-invalid:border-destructive"
                            onChange={(event) => setValue(event.target.value)}
                        />
                    </label>
                </>
            }
        >
            {details}
            <div className="grid gap-1.5">
                <p className="font-medium">New value</p>
                <code className="rounded-lg bg-primary/10 p-3 whitespace-pre-wrap">{JSON.stringify(value)}</code>
            </div>
        </ChangeDialog>
    );
}
