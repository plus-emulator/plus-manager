import { Form, Link } from '@inertiajs/react';
import { useState, type ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogTrigger,
    DialogContent,
    DialogHeader,
    DialogTitle,
    DialogDescription,
    DialogClose,
    DialogFooter,
} from '@/components/ui/dialog';
import { NativeSelect } from '@/components/native-select';
import { PendingLabel } from '@/components/pending-label';

export function Notice({ children }: { children: ReactNode }) {
    return (
        <p role="status" className="rounded-xl border bg-card p-5 text-sm text-muted-foreground shadow-xs">
            {children}
        </p>
    );
}

export function Choice({
    name,
    label,
    checked,
    yes = 'Yes',
    no = 'No',
}: {
    name: string;
    label: string;
    checked: boolean;
    yes?: string;
    no?: string;
}) {
    return (
        <label className="grid gap-1.5 font-medium">
            {label}
            <NativeSelect className="max-sm:h-11" name={name} defaultValue={checked ? '1' : '0'}>
                <option value="1">{yes}</option>
                <option value="0">{no}</option>
            </NativeSelect>
        </label>
    );
}

export type EditorDialog = {
    open: boolean;
    onOpenChange: (open: boolean) => void;
};

type EditorProps = {
    dialog?: EditorDialog;
    title: string;
    trigger: string;
    description: string;
    action: string;
    edit?: boolean;
    children: ReactNode;
    submit?: string;
    disabled?: boolean;
    onSaved?: () => void;
};

export function HotelEditor({
    dialog,
    title,
    trigger,
    description,
    action,
    edit,
    children,
    submit = 'Save',
    disabled,
    onSaved,
}: EditorProps) {
    const [localOpen, setLocalOpen] = useState(false);
    const { open, onOpenChange } = dialog ?? { open: localOpen, onOpenChange: setLocalOpen };
    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogTrigger
                render={
                    <Button disabled={disabled} className="max-sm:min-h-11" variant={edit ? 'outline' : 'default'} />
                }
            >
                {trigger}
            </DialogTrigger>
            <DialogContent className="grid-rows-1 sm:max-w-md">
                <Form
                    action={action}
                    method={edit ? 'put' : 'post'}
                    options={{ preserveScroll: true }}
                    onSuccess={(page) => {
                        if (!page.props.error) {
                            onOpenChange(false);
                            onSaved?.();
                        }
                    }}
                    className="grid min-h-0 grid-cols-1 grid-rows-[auto_minmax(5rem,1fr)_auto]"
                >
                    {({ errors, processing }) => (
                        <>
                            <DialogHeader className="pb-4">
                                <DialogTitle>{title}</DialogTitle>
                            </DialogHeader>
                            <div className="-mx-4 grid content-start gap-4 overflow-y-auto overscroll-contain border-t p-4">
                                <DialogDescription>{description}</DialogDescription>
                                {children}
                                {Object.entries(errors).map(([field, error]) => (
                                    <p role="alert" key={field} className="text-destructive">
                                        {error}
                                    </p>
                                ))}
                            </div>
                            <DialogFooter>
                                <DialogClose render={<Button type="button" variant="outline" disabled={processing} />}>
                                    Cancel
                                </DialogClose>
                                <Button type="submit" disabled={processing}>
                                    <PendingLabel pending={processing} idle={submit} busy="Saving..." />
                                </Button>
                            </DialogFooter>
                        </>
                    )}
                </Form>
            </DialogContent>
        </Dialog>
    );
}

export function PageLinks({ page, more, url }: { page: number; more: boolean; url: (page: number) => string }) {
    if (page === 1 && !more) return null;
    return (
        <nav className="flex items-center justify-between gap-2 pt-4 text-sm" aria-label="Pages">
            <Button
                nativeButton={false}
                variant="outline"
                disabled={page <= 1}
                render={<Link href={url(Math.max(1, page - 1))} />}
            >
                Previous
            </Button>
            Page {page}
            <Button nativeButton={false} variant="outline" disabled={!more} render={<Link href={url(page + 1)} />}>
                Next
            </Button>
        </nav>
    );
}
