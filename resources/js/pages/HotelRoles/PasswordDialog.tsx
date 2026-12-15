import { router } from '@inertiajs/react';
import { useState, type FormEvent, type ReactNode } from 'react';

import { FieldError } from '@/components/field-error';
import { PendingLabel } from '@/components/pending-label';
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
import { Label } from '@/components/ui/label';

export type Visit = {
    method: 'post' | 'put' | 'delete';
    url: string;
    data: Record<string, unknown>;
};

type Props = {
    visit: Visit | null;
    title: string;
    children: ReactNode;
    confirmLabel: string;
    destructive?: boolean;
    onClose: () => void;
    onSaved?: () => void;
    onFieldErrors?: (errors: Record<string, string>) => void;
};

export function PasswordDialog({
    visit,
    title,
    children,
    confirmLabel,
    destructive,
    onClose,
    onSaved,
    onFieldErrors,
}: Props) {
    const [password, setPassword] = useState('');
    const [error, setError] = useState<string>();
    const [sending, setSending] = useState(false);

    function close() {
        setPassword('');
        setError(undefined);
        onClose();
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        if (!visit) return;
        setSending(true);
        router.visit(visit.url, {
            method: visit.method,
            data: { ...visit.data, current_password: password },
            preserveScroll: true,
            preserveState: true,
            onSuccess: () => {
                close();
                onSaved?.();
            },
            onError: (errors) => {
                if (errors.current_password) {
                    setError(errors.current_password);
                    return;
                }
                close();
                onFieldErrors?.(errors);
            },
            onFinish: () => setSending(false),
        });
    }

    return (
        <Dialog open={visit !== null} onOpenChange={(open) => !open && close()}>
            <DialogContent className="sm:max-w-md">
                <form onSubmit={submit} className="grid gap-4" noValidate>
                    <DialogHeader>
                        <DialogTitle>{title}</DialogTitle>
                        <DialogDescription render={<div />}>{children}</DialogDescription>
                    </DialogHeader>
                    <div className="grid gap-1.5">
                        <Label htmlFor="hotel-role-password">Your current password</Label>
                        <Input
                            id="hotel-role-password"
                            type="password"
                            autoComplete="current-password"
                            value={password}
                            onChange={(event) => setPassword(event.target.value)}
                            aria-invalid={error ? true : undefined}
                            autoFocus
                        />
                        <FieldError message={error} />
                    </div>
                    <DialogFooter className="flex-row flex-wrap justify-end max-sm:*:grow">
                        <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
                        <Button
                            type="submit"
                            variant={destructive ? 'destructive' : 'default'}
                            disabled={sending || password.length === 0}
                        >
                            <PendingLabel pending={sending} idle={confirmLabel} busy="Saving..." />
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}
