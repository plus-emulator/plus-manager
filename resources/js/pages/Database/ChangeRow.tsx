import { useState } from 'react';

import { NativeSelect } from '@/components/native-select';
import { Input } from '@/components/ui/input';

import { ChangeDialog, type ChangeHandlers } from './ChangeDialog';

export type CreateField = {
    name: string;
    kind: 'text' | 'number' | 'image' | 'video' | 'flag';
    max: number;
};

export type RowAction =
    | { kind: 'create'; fields: CreateField[] }
    | { kind: 'delete'; keys: Record<string, string>; values: Record<string, string | null> };

function fieldRule({ name, kind, max }: CreateField, value: string) {
    const length = Array.from(value).length;
    switch (kind) {
        case 'flag':
            return { valid: value === '0' || value === '1', hint: '' };
        case 'number': {
            const min = name === 'slot' ? 0 : 1;
            return {
                valid: /^(0|[1-9][0-9]*)$/.test(value) && Number(value) >= min && Number(value) <= max,
                hint: 'Use a whole number from ' + min + ' to ' + max + ' with no leading zeros.',
            };
        }
        case 'image':
            return {
                valid: length <= max && /^[a-zA-Z0-9_-][a-zA-Z0-9._-]*$/.test(value) && !value.includes('..'),
                hint:
                    'Use a file name up to ' +
                    max +
                    ' characters. Use A-Z, a-z, 0-9, _ or -. A single dot is allowed after the first character.',
            };
        case 'video':
            return { valid: /^[a-zA-Z0-9_-]{11}$/.test(value), hint: 'Use the 11-character YouTube video ID.' };
        case 'text':
            return {
                valid: length > 0 && length <= max && value.trim() === value && !/[<>]/.test(value),
                hint: 'Use up to ' + max + ' characters with no angle brackets or extra spaces at either end.',
            };
    }
}

type Props = ChangeHandlers & { table: string; action: RowAction };

export function ChangeRow({ table, action, ...handlers }: Props) {
    const [draft, setDraft] = useState<Record<string, string>>({});
    const fields =
        action.kind === 'create'
            ? action.fields.map((field) => {
                  const value = draft[field.name] ?? '';
                  return { ...field, value, ...fieldRule(field, value) };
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
            editor={fields.map(({ name, kind, value, valid, hint }) => (
                <div key={name} className="grid gap-1.5">
                    <label className="font-medium" htmlFor={'row-' + name}>
                        {name}
                    </label>
                    {kind === 'flag' ? (
                        <NativeSelect
                            id={'row-' + name}
                            className="max-sm:h-11"
                            required
                            value={value}
                            onChange={(event) => setDraft({ ...draft, [name]: event.target.value })}
                        >
                            <option value="" disabled>
                                Choose a value
                            </option>
                            <option value="1">1 - Yes</option>
                            <option value="0">0 - No</option>
                        </NativeSelect>
                    ) : (
                        <>
                            <Input
                                id={'row-' + name}
                                aria-describedby={'hint-' + name}
                                required
                                inputMode={kind === 'number' ? 'numeric' : 'text'}
                                autoComplete="off"
                                autoCapitalize="off"
                                spellCheck={false}
                                value={value}
                                aria-invalid={!!value && !valid}
                                onChange={(event) => setDraft({ ...draft, [name]: event.target.value })}
                            />
                            <span
                                id={'hint-' + name}
                                className={
                                    value && !valid ? 'text-xs text-destructive' : 'text-xs text-muted-foreground'
                                }
                            >
                                {hint}
                            </span>
                        </>
                    )}
                </div>
            ))}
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
