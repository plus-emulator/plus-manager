import { useForm } from '@inertiajs/react';
import { TriangleAlertIcon, UploadIcon } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { FieldError } from '@/components/field-error';
import { PendingLabel } from '@/components/pending-label';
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
    DialogTrigger,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { formatBytes } from '@/lib/format';

type Props = {
    url: string;
    title: string;
    description: string;
    warning: string;
    accept: string;
    maxMb: number;
    triggerLabel?: string;
    triggerVariant?: 'default' | 'outline';
};

export function PackageUploadDialog({
    url,
    title,
    description,
    warning,
    accept,
    maxMb,
    triggerLabel = 'Upload',
    triggerVariant = 'default',
}: Props) {
    const [open, setOpen] = useState(false);
    const form = useForm<{ package: File | null; replace: boolean }>({ package: null, replace: false });

    function changeOpen(next: boolean) {
        setOpen(next);
        if (!next) {
            form.reset();
            form.clearErrors();
        }
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        form.post(url, {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => changeOpen(false),
        });
    }

    const progress = form.progress?.percentage;
    const id = `package-${url.replace(/\W/g, '')}`;

    return (
        <Dialog open={open} onOpenChange={changeOpen}>
            <DialogTrigger
                render={
                    <Button variant={triggerVariant}>
                        <UploadIcon />
                        {triggerLabel}
                    </Button>
                }
            />
            <DialogContent className="sm:max-w-md">
                <form onSubmit={submit} className="grid gap-4" noValidate>
                    <DialogHeader>
                        <DialogTitle>{title}</DialogTitle>
                        <DialogDescription>
                            {description} At most {maxMb} MB.
                        </DialogDescription>
                    </DialogHeader>
                    <p className="flex gap-2 rounded-lg bg-warning/10 p-3 text-sm">
                        <TriangleAlertIcon className="mt-0.5 size-4 shrink-0 text-warning" />
                        {warning}
                    </p>
                    <div className="grid content-start gap-1.5">
                        <Label htmlFor={id}>Package</Label>
                        <Input
                            id={id}
                            type="file"
                            accept={accept}
                            onChange={(event) => form.setData('package', event.target.files?.[0] ?? null)}
                            aria-invalid={form.errors.package ? true : undefined}
                        />
                        {form.data.package && !form.errors.package && (
                            <p className="text-xs text-muted-foreground tabular-nums">
                                {formatBytes(form.data.package.size)}
                            </p>
                        )}
                        <FieldError message={form.errors.package} />
                    </div>
                    <Label className="font-normal">
                        <Checkbox
                            checked={form.data.replace}
                            onCheckedChange={(checked) => form.setData('replace', checked === true)}
                        />
                        Replace it when it is already installed
                    </Label>
                    {progress !== undefined && (
                        <div
                            className="h-1.5 overflow-hidden rounded-full bg-muted"
                            role="progressbar"
                            aria-valuenow={progress}
                            aria-label="Upload progress"
                        >
                            <div className="h-full bg-primary transition-[width]" style={{ width: `${progress}%` }} />
                        </div>
                    )}
                    <DialogFooter>
                        <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
                        <Button type="submit" disabled={form.data.package === null || form.processing}>
                            <PendingLabel pending={form.processing} idle="Upload" busy="Uploading" />
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}
