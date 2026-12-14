import { ArrowRightIcon, KeyRoundIcon } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import { Input } from '@/components/ui/input';

import { ChangeDialog, type ChangeHandlers } from './ChangeDialog';
import { Field, fieldError, type FieldControl, type FieldSchema } from './Field';

export type EditableField = { column: string; original: string | null; schema: FieldSchema };
export type EditAction = {
    kind: 'edit';
    keys: Record<string, string>;
    fields: EditableField[];
    focus?: string;
    prefill?: Record<string, string | null>;
};

export function EditRow({
    table,
    action,
    onClose,
    ...handlers
}: ChangeHandlers & { table: string; action: EditAction }) {
    const [draft, setDraft] = useState(() => ({
        ...Object.fromEntries(action.fields.map(({ column, original }) => [column, original])),
        ...action.prefill,
    }));
    const [search, setSearch] = useState('');
    const focus = useRef<FieldControl>(null);
    const changes = action.fields
        .filter(({ column, original }) => draft[column] !== original)
        .map((field) => ({ ...field, value: draft[field.column] }));
    const productType = table === 'catalog_offer_products' ? draft.product_type : null;
    const target = action.fields.find(({ schema }) => productType && schema.product_target === productType);
    const incompatible = action.fields.find(
        ({ column, schema }) =>
            productType && schema.product_target && schema.product_target !== productType && draft[column] !== null,
    );
    const message = incompatible
        ? `Set ${incompatible.column} to NULL or choose ${incompatible.schema.product_target} as the product type.`
        : target && !draft[target.column]
          ? `Enter ${target.column} for this product type.`
          : null;
    const valid = !message && changes.every(({ value, schema }) => !fieldError(schema, value));
    const dirty = changes.length > 0;
    const visible = action.fields.filter(({ column }) => column.toLowerCase().includes(search.trim().toLowerCase()));

    function change(column: string, value: string | null) {
        const next = { ...draft, [column]: value };
        if (column === 'product_type' && productType) {
            for (const field of action.fields) {
                const type = field.schema.product_target;
                if (type) next[field.column] = type === value ? (draft[field.column] ?? field.original) : null;
            }
        }
        setDraft(next);
    }

    useEffect(() => {
        if (!dirty) return;
        function warn(event: BeforeUnloadEvent) {
            event.preventDefault();
        }
        window.addEventListener('beforeunload', warn);
        return () => window.removeEventListener('beforeunload', warn);
    }, [dirty]);

    return (
        <ChangeDialog
            {...handlers}
            kind="edit"
            initialReview={!!action.prefill && dirty && valid}
            target={table}
            initialField={focus}
            onClose={() => {
                const unchanged =
                    action.prefill && action.fields.every(({ column }) => action.prefill?.[column] === draft[column]);
                if (!dirty || unchanged || window.confirm('Discard your changes to this row?')) onClose();
            }}
            payload={{
                table,
                keys: JSON.stringify(action.keys),
                changes: JSON.stringify(changes.map(({ column, original, value }) => ({ column, original, value }))),
            }}
            valid={dirty && valid}
            description={
                <span className="flex flex-wrap items-center gap-x-4 gap-y-1">
                    <code className="font-semibold text-foreground">{table}</code>
                    {Object.entries(action.keys).map(([name, key]) => (
                        <code key={name} className="inline-flex items-center gap-1">
                            <KeyRoundIcon className="size-3" aria-label="Primary key" />
                            {name} = {key}
                        </code>
                    ))}
                </span>
            }
            editor={
                <div className="flex min-h-0 flex-col gap-3">
                    <div className="flex items-center justify-between gap-2">
                        {action.fields.length > 6 ? (
                            <Input
                                type="search"
                                aria-label="Find a field"
                                placeholder="Find a field"
                                value={search}
                                onChange={(event) => setSearch(event.target.value)}
                                className="max-w-60"
                            />
                        ) : (
                            <span className="font-medium">Editable fields</span>
                        )}
                        <span className="shrink-0 text-xs tabular-nums text-muted-foreground" role="status">
                            {changes.length} of {action.fields.length} changed
                        </span>
                    </div>
                    {productType && (
                        <p className="text-sm text-muted-foreground">
                            Changing the type clears other product references. Disable the affected offers before
                            changing the offer or position.
                        </p>
                    )}
                    <div className="min-h-0 divide-y overflow-y-auto overscroll-contain rounded-lg border">
                        {visible.map(({ column, original, schema }) => (
                            <Field
                                key={column}
                                name={column}
                                schema={schema}
                                original={original}
                                value={draft[column]}
                                inputRef={
                                    action.focus === column
                                        ? (control) => {
                                              focus.current = control;
                                          }
                                        : undefined
                                }
                                onChange={(value) => change(column, value)}
                            />
                        ))}
                        {!visible.length && <p className="p-4 text-muted-foreground">No matching fields.</p>}
                    </div>
                    {!valid && (
                        <p role="alert" className="text-destructive">
                            {message ?? 'Check the highlighted fields.'}{' '}
                            {search && (
                                <button className="underline" onClick={() => setSearch('')}>
                                    Show all fields
                                </button>
                            )}
                        </p>
                    )}
                </div>
            }
        >
            <dl className="divide-y rounded-lg border">
                {changes.map(({ column, original, value }) => (
                    <div key={column} className="grid gap-2 p-3">
                        <dt className="font-mono text-xs font-medium text-muted-foreground">{column}</dt>
                        <dd className="grid items-center gap-2 sm:grid-cols-[1fr_auto_1fr]">
                            <code className="rounded-md bg-muted p-2 whitespace-pre-wrap">
                                <span className="sr-only">Before </span>
                                {original === null ? <em>NULL</em> : JSON.stringify(original)}
                            </code>
                            <ArrowRightIcon className="size-4 text-muted-foreground max-sm:rotate-90" />
                            <code className="rounded-md bg-primary/10 p-2 whitespace-pre-wrap">
                                <span className="sr-only">After </span>
                                {value === null ? <em>NULL</em> : JSON.stringify(value)}
                            </code>
                        </dd>
                    </div>
                ))}
            </dl>
        </ChangeDialog>
    );
}
