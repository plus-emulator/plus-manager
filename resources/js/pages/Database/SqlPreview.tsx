import { usePage } from '@inertiajs/react';
import { useState } from 'react';

import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';

import type { ChangeHandlers } from './ChangeDialog';
import { ChangeRow, type CreateField } from './ChangeRow';
import { EditRow } from './EditRow';
import type { Column } from './Structure';

export type Preview =
    | { kind: 'create'; values: Record<string, string> }
    | { kind: 'edit'; values: Record<string, string | null> }
    | { kind: 'delete' };

type Props = ChangeHandlers & {
    preview: Preview;
    table: string;
    columns: Column[];
    rows: (string | null)[][];
    create_fields: CreateField[];
};

export function SqlPreview({ preview, table, columns, rows, create_fields, ...handlers }: Props) {
    if (preview.kind === 'create') {
        return (
            <ChangeRow
                {...handlers}
                table={table}
                action={{ kind: 'create', fields: create_fields, prefill: preview.values }}
            />
        );
    }
    const row = rows[0];
    const keys = Object.fromEntries(
        columns.flatMap(({ primary, name }, i) => (primary ? [[name, String(row[i])]] : [])),
    );
    if (preview.kind === 'delete') {
        const values = Object.fromEntries(columns.map(({ name }, i) => [name, row[i]]));
        return <DeletePreview {...handlers} table={table} keys={keys} values={values} />;
    }
    const fields = columns.flatMap(({ name, schema }, i) =>
        Object.hasOwn(preview.values, name) ? [{ column: name, original: row[i], schema }] : [],
    );
    return <EditRow {...handlers} table={table} action={{ kind: 'edit', keys, fields, prefill: preview.values }} />;
}

function DeletePreview({
    table,
    keys,
    values,
    ...handlers
}: ChangeHandlers & {
    table: string;
    keys: Record<string, string>;
    values: Record<string, string | null>;
}) {
    const user = usePage().props.auth.user;
    const preference = 'database.skip-delete-warning.' + user?.id;
    const [remember, setRemember] = useState(false);
    const [review, setReview] = useState(() => {
        try {
            return !!user && localStorage.getItem(preference) === 'yes';
        } catch {
            return false;
        }
    });
    function proceed() {
        if (remember && user) {
            try {
                localStorage.setItem(preference, 'yes');
            } catch {
                setRemember(false);
            }
        }
        setReview(true);
    }
    if (review) {
        return <ChangeRow {...handlers} table={table} action={{ kind: 'delete', keys, values }} />;
    }
    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open) handlers.onClose();
            }}
        >
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle>Review a permanent deletion?</DialogTitle>
                    <DialogDescription>
                        This query targets one row in <code>{table}</code>. You cannot undo the deletion. Check the row
                        and confirm with your password on the next screen.
                    </DialogDescription>
                </DialogHeader>
                <label className="flex items-center gap-2 text-sm">
                    <Checkbox checked={remember} onCheckedChange={setRemember} />
                    Do not show again on this browser
                </label>
                <DialogFooter>
                    <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
                    <Button variant="destructive" onClick={proceed}>
                        Review row
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}
