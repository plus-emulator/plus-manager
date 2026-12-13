import { useHttp } from '@inertiajs/react';
import { useState } from 'react';

import { Alert } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { PendingLabel } from '@/components/pending-label';

export type Cell = {
    table: string;
    column: string;
    keys: Record<string, string>;
    original: string;
};

type Props = {
    cell: Cell;
    onClose: () => void;
    onSaved: () => void;
    onFailure: (message: string) => void;
};

export function EditCell({ cell, onClose, onSaved, onFailure }: Props) {
    const [review, setReview] = useState(false);
    const target = cell.table + '.' + cell.column;
    const initial = {
        ...cell,
        keys: JSON.stringify(cell.keys),
        value: cell.original,
        confirmation: '',
        current_password: '',
    };
    const form = useHttp<typeof initial, { error: string | null }>(initial);
    const { value, confirmation, current_password } = form.data;
    const length = Array.from(value).length;
    const valid = value.trim().length > 0 && value.trim() === value && length <= 512 && !/[<>]/.test(value);
    const confirmed = confirmation === target && current_password.length > 0;
    const uncertain =
        'Could not confirm the change. Run the query again and check the value before trying another edit.';

    async function save() {
        if (!review || !confirmed || form.processing) return;
        try {
            const response = await form.post('/database/edits');
            if (response === undefined) {
                form.reset('current_password');
                return;
            }
            if (response?.error === null) {
                onSaved();
            } else {
                onFailure(response?.error ?? uncertain);
            }
        } catch {
            onFailure(uncertain);
        }
    }

    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open && !form.processing) onClose();
            }}
        >
            <DialogContent className="sm:max-w-md" showCloseButton={!form.processing}>
                <DialogHeader>
                    <DialogTitle>{review ? 'Review change' : 'Edit value'}</DialogTitle>
                    <DialogDescription>
                        Change one value in <code className="text-foreground">{target}</code>.
                    </DialogDescription>
                </DialogHeader>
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
                {review ? (
                    <>
                        <div className="grid gap-1.5">
                            <p className="font-medium">New value</p>
                            <code className="rounded-lg bg-primary/10 p-3 whitespace-pre-wrap">
                                {JSON.stringify(value)}
                            </code>
                        </div>
                        <label className="grid gap-1.5">
                            <span>
                                Type <code>{target}</code> to confirm
                            </span>
                            <Input
                                autoComplete="off"
                                autoCapitalize="off"
                                spellCheck={false}
                                value={confirmation}
                                disabled={form.processing}
                                onChange={(event) => form.setData('confirmation', event.target.value)}
                            />
                        </label>
                        <label className="grid gap-1.5">
                            Your current password
                            <Input
                                type="password"
                                autoComplete="current-password"
                                disabled={form.processing}
                                value={current_password}
                                onChange={(event) => form.setData('current_password', event.target.value)}
                            />
                        </label>
                        {form.hasErrors && <Alert variant="destructive">{Object.values(form.errors).join(' ')}</Alert>}
                    </>
                ) : (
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
                            onChange={(event) => form.setData('value', event.target.value)}
                        />
                    </label>
                )}
                <DialogFooter>
                    {review ? (
                        <>
                            <Button
                                variant="outline"
                                disabled={form.processing}
                                onClick={() => {
                                    form.resetAndClearErrors('confirmation', 'current_password');
                                    setReview(false);
                                }}
                            >
                                Back
                            </Button>
                            <Button disabled={!confirmed || form.processing} onClick={save}>
                                <PendingLabel pending={form.processing} idle="Save change" busy="Saving..." />
                            </Button>
                        </>
                    ) : (
                        <>
                            <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
                            <Button disabled={value === cell.original || !valid} onClick={() => setReview(true)}>
                                Review change
                            </Button>
                        </>
                    )}
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}
