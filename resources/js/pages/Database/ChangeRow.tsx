import { useState } from 'react';

import { ChangeDialog, type ChangeHandlers } from './ChangeDialog';
import { Field, fieldError, type FieldSchema } from './Field';

export type CreateField = {
    name: string;
    kind: 'text' | 'number' | 'image' | 'video' | 'flag';
    max: number;
    schema: FieldSchema;
};

export type RowAction =
    | { kind: 'create'; fields: CreateField[]; prefill?: Record<string, string> }
    | { kind: 'delete'; keys: Record<string, string>; values: Record<string, string | null> };

type Props = ChangeHandlers & { table: string; action: RowAction };

export function ChangeRow({ table, action, ...handlers }: Props) {
    const [draft, setDraft] = useState<Record<string, string | null>>(
        action.kind === 'create' ? (action.prefill ?? {}) : {},
    );
    const fields =
        action.kind === 'create'
            ? action.fields.map((field) => {
                  const value = draft[field.name] ?? '';
                  return { ...field, value, valid: value !== '' && !fieldError(field.schema, value) };
              })
            : [];
    const values =
        action.kind === 'create' ? Object.fromEntries(fields.map(({ name, value }) => [name, value])) : action.values;
    const target =
        action.kind === 'create'
            ? 'CREATE ' + table
            : 'DELETE ' +
              table +
              ' ' +
              Object.keys(action.keys)
                  .sort()
                  .map((name) => name + '=' + action.keys[name])
                  .join(', ');

    return (
        <ChangeDialog
            {...handlers}
            kind={action.kind}
            initialReview={action.kind === 'create' && !!action.prefill}
            target={target}
            payload={{ table, values: JSON.stringify(values) }}
            valid={fields.every((field) => field.valid)}
            description={
                action.kind === 'create' ? (
                    <>
                        Add one row to <code className="text-foreground">{table}</code>. All fields are required.
                    </>
                ) : (
                    <>
                        Permanently delete this row from <code className="text-foreground">{table}</code>. You cannot
                        undo this.
                    </>
                )
            }
            editor={
                <div className="min-h-0 divide-y overflow-y-auto overscroll-contain rounded-lg border">
                    {fields.map(({ name, value, schema }) => (
                        <Field
                            key={name}
                            name={name}
                            schema={schema}
                            value={value}
                            onChange={(next) => setDraft({ ...draft, [name]: next })}
                        />
                    ))}
                </div>
            }
        >
            <dl className="grid gap-3 rounded-lg bg-muted p-3">
                {Object.entries(values).map(([name, value]) => (
                    <div className="grid gap-1" key={name}>
                        <dt className="font-medium">{name}</dt>
                        <dd className="font-mono whitespace-pre-wrap">
                            {value === null ? 'NULL' : JSON.stringify(value)}
                        </dd>
                    </div>
                ))}
            </dl>
        </ChangeDialog>
    );
}
