import { useHttp } from '@inertiajs/react';
import { useEffect, useRef, useState, type ReactNode } from 'react';

import { PendingLabel } from '@/components/pending-label';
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

export type ChangeHandlers = {
    onClose: () => void;
    onSaved: () => void;
    onFailure: (message: string) => void;
};

type Props = ChangeHandlers & {
    kind: 'edit' | 'create' | 'delete';
    target: string;
    description: ReactNode;
    payload: Record<string, string>;
    editor?: ReactNode;
    valid: boolean;
    children: ReactNode;
};

const labels = {
    edit: { title: 'Edit value', review: 'Review change', submit: 'Save change', busy: 'Saving...' },
    create: { title: 'Create row', review: 'Review new row', submit: 'Create row', busy: 'Creating...' },
    delete: { title: 'Delete row', review: 'Review deletion', submit: 'Delete row', busy: 'Deleting...' },
};

export function ChangeDialog({
    kind,
    target,
    description,
    payload,
    editor,
    valid,
    children,
    onClose,
    onSaved,
    onFailure,
}: Props) {
    const removing = kind === 'delete';
    const [review, setReview] = useState(removing);
    const heading = useRef<HTMLHeadingElement>(null);

    useEffect(() => {
        heading.current?.focus();
    }, [review]);

    const label = labels[kind];
    const initial = { confirmation: '', current_password: '' };
    const form = useHttp<typeof initial, { error: string | null }>(initial);
    const { confirmation, current_password } = form.data;
    const confirmed = confirmation === target && current_password.length > 0;
    const uncertain = 'Could not confirm the change. Reload the table and check the row before trying again.';

    async function save() {
        if (!review || !valid || !confirmed || form.processing) return;
        form.transform((data) => ({ ...payload, ...data }));
        try {
            const response = removing
                ? await form.delete('/database/rows')
                : await form.post(kind === 'edit' ? '/database/edits' : '/database/rows');
            if (response === undefined) return;
            if (response?.error === null) {
                onSaved();
            } else {
                onFailure(response?.error ?? uncertain);
            }
        } catch {
            onFailure(uncertain);
        } finally {
            form.setData('current_password', '');
        }
    }

    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open && !form.processing) onClose();
            }}
        >
            <DialogContent initialFocus={heading} className="sm:max-w-md" showCloseButton={!form.processing}>
                <DialogHeader>
                    <DialogTitle tabIndex={-1} ref={heading}>
                        {review ? label.review : label.title}
                    </DialogTitle>
                    <DialogDescription>{description}</DialogDescription>
                </DialogHeader>
                {review ? (
                    <>
                        {children}
                        <label className="grid gap-1.5">
                            <span>
                                Type <code className="whitespace-pre-wrap">{target}</code> to confirm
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
                    editor
                )}
                <DialogFooter>
                    {review && !removing ? (
                        <Button
                            variant="outline"
                            disabled={form.processing}
                            onClick={() => {
                                form.resetAndClearErrors();
                                setReview(false);
                            }}
                        >
                            Back
                        </Button>
                    ) : (
                        <DialogClose render={<Button disabled={form.processing} variant="outline" />}>
                            Cancel
                        </DialogClose>
                    )}
                    {review ? (
                        <Button
                            variant={removing ? 'destructive' : 'default'}
                            disabled={!valid || !confirmed || form.processing}
                            onClick={save}
                        >
                            <PendingLabel pending={form.processing} idle={label.submit} busy={label.busy} />
                        </Button>
                    ) : (
                        <Button disabled={!valid} onClick={() => setReview(true)}>
                            {label.review}
                        </Button>
                    )}
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}
