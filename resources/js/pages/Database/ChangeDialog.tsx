import { useHttp } from '@inertiajs/react';
import { useEffect, useRef, useState, type ReactNode, type RefObject } from 'react';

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

import type { FieldControl } from './Field';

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
    initialReview?: boolean;
    initialField?: RefObject<FieldControl | null>;
    valid: boolean;
    children: ReactNode;
};

const labels = {
    edit: { title: 'Edit row', review: 'Review changes', submit: 'Save row', busy: 'Saving...' },
    create: { title: 'Create row', review: 'Review new row', submit: 'Create row', busy: 'Creating...' },
    delete: { title: 'Delete row', review: 'Review deletion', submit: 'Delete row', busy: 'Deleting...' },
};

export function ChangeDialog({
    kind,
    target,
    description,
    payload,
    editor,
    initialField,
    initialReview = false,
    valid,
    children,
    onClose,
    onSaved,
    onFailure,
}: Props) {
    const demo = import.meta.env.MODE === 'demo';
    const removing = kind === 'delete';
    const editing = kind === 'edit';
    const [review, setReview] = useState(removing || initialReview);
    const heading = useRef<HTMLHeadingElement>(null);
    const [failure, setFailure] = useState('');

    useEffect(() => {
        const field = !review && initialField?.current;
        if (field) {
            field.focus();
            if ('select' in field) field.select();
        } else {
            heading.current?.focus();
        }
    }, [review, initialField]);

    const label = labels[kind];
    const initial = { confirmation: editing ? target : '', current_password: '' };
    const form = useHttp<typeof initial, { error: string | null }>(initial);
    const { confirmation, current_password } = form.data;
    const confirmed = confirmation === target && (demo || current_password.length > 0);
    const uncertain = 'Could not confirm the change. Reload the table and check the row before trying again.';

    async function save() {
        if (!review || !valid || !confirmed || form.processing) return;
        setFailure('');
        form.transform((data) => (demo ? { ...payload, confirmation: data.confirmation } : { ...payload, ...data }));
        try {
            const response = removing
                ? await form.delete('/database/rows')
                : editing
                  ? await form.put('/database/rows')
                  : await form.post('/database/rows');
            if (response === undefined) return;
            if (response?.error === null) {
                onSaved();
            } else if (editing && response?.error) {
                setFailure(response.error);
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
            <DialogContent
                initialFocus={() => initialField?.current ?? heading.current}
                className={
                    removing ? 'sm:max-w-md' : 'grid-rows-[auto_minmax(0,1fr)_auto] overflow-hidden sm:max-w-2xl'
                }
                showCloseButton={!form.processing}
            >
                <DialogHeader>
                    <DialogTitle tabIndex={-1} ref={heading}>
                        {review ? label.review : label.title}
                    </DialogTitle>
                    <DialogDescription>{description}</DialogDescription>
                </DialogHeader>
                {review ? (
                    <div className="grid content-start gap-4 overflow-y-auto overscroll-contain p-1">
                        {children}
                        {!editing && (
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
                        )}
                        {demo ? (
                            <p className="text-sm text-muted-foreground">
                                This change affects only the sample hotel in this tab.
                            </p>
                        ) : (
                            <label className="grid gap-1.5">
                                Your current password
                                <Input
                                    type="password"
                                    autoComplete="current-password"
                                    onKeyDown={(event) => {
                                        if (
                                            editing &&
                                            event.key === 'Enter' &&
                                            !event.nativeEvent.isComposing &&
                                            !event.repeat
                                        )
                                            void save();
                                    }}
                                    disabled={form.processing}
                                    value={current_password}
                                    onChange={(event) => form.setData('current_password', event.target.value)}
                                />
                            </label>
                        )}
                        {form.hasErrors && <Alert variant="destructive">{Object.values(form.errors).join(' ')}</Alert>}
                        {failure && <Alert variant="destructive">{failure}</Alert>}
                    </div>
                ) : (
                    editor
                )}
                <DialogFooter className={editing ? 'flex-row justify-end' : undefined}>
                    {review && !removing ? (
                        <Button
                            variant="outline"
                            disabled={form.processing}
                            onClick={() => {
                                form.resetAndClearErrors();
                                setFailure('');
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
