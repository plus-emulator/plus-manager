import { KeyRoundIcon, Undo2Icon } from 'lucide-react';
import { useState, type ChangeEvent, type RefCallback } from 'react';

import { NativeSelect } from '@/components/native-select';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';

export type FieldSchema = {
    sql_type: string;
    kind: 'integer' | 'decimal' | 'enum' | 'text' | 'flag' | 'image' | 'video' | 'binary' | 'other';
    nullable: boolean;
    allow_null: boolean;
    allow_empty: boolean;
    product_target: string | null;
    options: string[];
    min: string | null;
    max: string | null;
    max_chars: number | null;
    limit: number | null;
};

export function fieldHint({ kind, min, max, limit }: FieldSchema): string {
    switch (kind) {
        case 'integer':
            return min !== null && max !== null ? 'Whole number from ' + min + ' to ' + max : 'Whole number';
        case 'decimal':
            return (min === '0' ? 'Use zero or more. ' : '') + 'Match the stored decimal format.';
        case 'image':
            return (
                (limit === null ? '' : 'Up to ' + limit + ' characters. ') +
                'Use letters, digits, _ or -. Single dots are allowed after the first character.'
            );
        case 'video':
            return '11-character YouTube video ID';
        case 'binary':
            return (
                'Hex digits, two for each byte' + (limit === null ? '' : '. Up to ' + Math.floor(limit / 2) + ' bytes')
            );
        case 'text':
            return limit === null ? '' : 'Up to ' + limit + ' characters';
        default:
            return '';
    }
}

export function fieldError(schema: FieldSchema, value: string | null): string | null {
    if (value === null) return schema.allow_null ? null : 'Enter a value.';
    if (!value && !schema.allow_empty && schema.kind !== 'enum') return 'Enter a value.';
    if (schema.limit !== null && Array.from(value).length > schema.limit) {
        return 'Use at most ' + schema.limit + ' characters.';
    }
    switch (schema.kind) {
        case 'enum':
            return schema.options.includes(value) ? null : 'Choose a listed value.';
        case 'integer': {
            if (!/^(0|-?[1-9][0-9]{0,19})$/.test(value)) return 'Enter a whole number without leading zeros.';
            const number = BigInt(value);
            if (
                (schema.min !== null && number < BigInt(schema.min)) ||
                (schema.max !== null && number > BigInt(schema.max))
            ) {
                return fieldHint(schema);
            }
            return null;
        }
        case 'decimal':
            if (schema.min === '0' && value.startsWith('-')) return 'Use zero or a positive number.';
            return /^-?[0-9]+(?:\.[0-9]+)?(?:[eE][+-]?[0-9]+)?$/.test(value) ? null : 'Enter a number.';
        case 'flag':
            return value === '0' || value === '1' ? null : 'Choose Yes or No.';
        case 'image':
            return /^[a-zA-Z0-9_-][a-zA-Z0-9._-]*$/.test(value) && !value.includes('..') ? null : fieldHint(schema);
        case 'video':
            return /^[a-zA-Z0-9_-]{11}$/.test(value) ? null : fieldHint(schema);
        case 'binary':
            return /^(?:[0-9A-F]{2})*$/.test(value) ? null : 'Enter the bytes as pairs of hex digits, such as 0AFF.';
        case 'text':
            return null;
        case 'other':
            return 'This type cannot be changed here.';
    }
}

export type FieldControl = HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement;

type Props = {
    name: string;
    schema: FieldSchema;
    value: string | null;
    original?: string | null;
    primary?: boolean;
    readOnly?: string | null;
    onChange: (value: string | null) => void;
    inputRef?: RefCallback<FieldControl>;
};

function hasLineBreak(text: string | null | undefined) {
    return !!text && /[\r\n]/.test(text);
}

function withLineEndings(text: string, original: string | null | undefined) {
    const endings = original?.match(/\r\n|\r|\n/g) ?? [];
    let line = 0;
    return text.replace(/\n/g, () => endings[line++] ?? endings[0] ?? '\n');
}

export function Field({ name, schema, value, original, primary, readOnly, onChange, inputRef }: Props) {
    const editing = original !== undefined;
    const locked = !!readOnly;
    const changed = editing && original !== value;
    const error = !locked && (editing ? changed : !!value) && fieldError(schema, value);
    const { kind, limit } = schema;
    const [multiline] = useState(
        () => kind === 'text' && ((limit !== null && limit > 100) || hasLineBreak(original) || hasLineBreak(value)),
    );
    const unsigned = schema.min !== null && !schema.min.startsWith('-');
    const options = kind === 'flag' ? ['0', '1'] : schema.options;
    const selected = value === null ? -1 : options.indexOf(value);
    const count = !locked && limit !== null && (kind === 'text' || kind === 'image' || kind === 'video');
    const hint = error || readOnly || (kind === 'text' ? '' : fieldHint(schema));
    const input = {
        id: (editing ? 'edit-' : 'row-') + name,
        ref: inputRef,
        required: !locked && value !== null && !schema.allow_empty,
        value: value ?? '',
        onChange: (event: ChangeEvent<FieldControl>) =>
            onChange(kind === 'binary' ? event.target.value.toUpperCase() : event.target.value),
        'aria-invalid': !!error,
        'aria-describedby': hint || count ? 'hint-' + name : undefined,
        className: 'h-9 font-mono max-sm:h-11 pointer-coarse:h-11',
    };
    const text = {
        ...input,
        className: input.className + ' read-only:bg-muted/50',
        readOnly: locked,
        placeholder: value === null ? 'NULL' : undefined,
        autoComplete: 'off',
        autoCapitalize: 'off',
        spellCheck: false,
    };

    return (
        <div
            data-changed={changed}
            className="grid items-start gap-1.5 p-3 data-[changed=true]:bg-primary/5 sm:grid-cols-[minmax(0,1fr)_minmax(0,2fr)] sm:gap-4"
        >
            <div className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5 sm:grid">
                <label htmlFor={input.id} className="font-mono text-sm font-medium wrap-anywhere">
                    {primary && <KeyRoundIcon className="mr-1 inline size-3.5 text-primary" aria-label="Primary key" />}
                    {name}
                </label>
                <span className="font-mono text-xs wrap-anywhere text-muted-foreground">{schema.sql_type}</span>
            </div>
            <div className="grid min-w-0 gap-1">
                <div className="flex items-start gap-1">
                    {kind === 'enum' || kind === 'flag' ? (
                        <NativeSelect
                            {...input}
                            disabled={locked}
                            value={selected < 0 ? '' : selected}
                            onChange={(event) => onChange(options[Number(event.target.value)])}
                        >
                            {selected < 0 && (
                                <option value="" disabled>
                                    {value === null ? 'NULL' : value || 'Choose a value'}
                                </option>
                            )}
                            {options.map((option, index) => (
                                <option key={option} value={index}>
                                    {kind === 'flag'
                                        ? option === '1'
                                            ? '1 - Yes'
                                            : '0 - No'
                                        : option || "'' (empty string)"}
                                </option>
                            ))}
                        </NativeSelect>
                    ) : multiline ? (
                        <textarea
                            {...text}
                            rows={3}
                            value={(value ?? '').replace(/\r\n?/g, '\n')}
                            onChange={(event) => onChange(withLineEndings(event.target.value, original))}
                            className="min-h-20 w-full min-w-0 resize-y rounded-lg border border-input bg-transparent px-2.5 py-2 font-mono text-base outline-none read-only:bg-muted/50 focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 aria-invalid:border-destructive md:text-sm dark:bg-input/30"
                        />
                    ) : (
                        <Input
                            {...text}
                            inputMode={
                                kind === 'integer' && unsigned
                                    ? 'numeric'
                                    : kind === 'decimal' && unsigned
                                      ? 'decimal'
                                      : 'text'
                            }
                        />
                    )}
                    {editing && !locked && schema.allow_null && (
                        <Button
                            size="sm"
                            variant="outline"
                            className="h-9 px-2 font-mono text-xs max-sm:h-11 pointer-coarse:h-11"
                            aria-label={'Set ' + name + ' to NULL'}
                            disabled={value === null}
                            onClick={() => onChange(null)}
                        >
                            Set NULL
                        </Button>
                    )}
                    {editing && !locked && (
                        <Button
                            size="icon-lg"
                            variant="ghost"
                            className="max-sm:size-11 pointer-coarse:size-11"
                            aria-label={'Reset ' + name}
                            title="Restore original value"
                            disabled={!changed}
                            onClick={() => onChange(original)}
                        >
                            <Undo2Icon />
                        </Button>
                    )}
                </div>
                {(hint || count) && (
                    <div id={'hint-' + name} className="flex justify-between gap-2 text-xs text-muted-foreground">
                        <span className={error ? 'text-destructive' : undefined}>{hint}</span>
                        {count && (
                            <span className="shrink-0 tabular-nums">
                                {Array.from(value ?? '').length} / {limit}
                            </span>
                        )}
                    </div>
                )}
            </div>
        </div>
    );
}
