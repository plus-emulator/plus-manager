import { Head, Link } from '@inertiajs/react';

import { Button } from '@/components/ui/button';

interface Props {
    error: {
        status: number;
        message: string;
    };
}

const titles: Record<number, string> = {
    403: 'You do not have access to this page',
    404: 'This page does not exist',
    419: 'The page expired',
    429: 'Too many tries',
    500: 'Something went wrong on the server',
    503: 'The panel is not available right now',
};

export default function Error({ error }: Props) {
    const title = titles[error.status] ?? 'Something went wrong';

    return (
        <>
            <Head title={title} />
            <main className="flex min-h-svh items-center justify-center bg-sidebar px-6">
                <div className="grid max-w-md gap-4">
                    <p className="text-sm font-medium text-muted-foreground tabular-nums">Error {error.status}</p>
                    <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
                    <p className="text-sm text-muted-foreground">{error.message}</p>
                    <div>
                        <Button variant="outline" nativeButton={false} render={<Link href="/" />}>
                            Go to the dashboard
                        </Button>
                    </div>
                </div>
            </main>
        </>
    );
}
