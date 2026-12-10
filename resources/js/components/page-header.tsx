import { Head } from '@inertiajs/react';
import type { ReactNode } from 'react';

type Props = { title: string; description?: string; actions?: ReactNode };

export function PageHeader({ title, description, actions }: Props) {
    return (
        <>
            <Head title={title} />
            <div className="flex flex-wrap items-end justify-between gap-4 pt-2 pb-6">
                <div className="grid gap-1">
                    <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
                    {description && <p className="max-w-prose text-sm text-muted-foreground">{description}</p>}
                </div>
                {actions && <div className="flex items-center gap-2">{actions}</div>}
            </div>
        </>
    );
}
