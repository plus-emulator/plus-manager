import { Head, Link } from '@inertiajs/react';

import { Button } from '@/components/ui/button';

export default function RecoveryCodes({ codes }: { codes: string[] }) {
    return (
        <>
            <Head title="Save your recovery codes" />
            <main className="flex min-h-svh items-center justify-center bg-sidebar px-4 py-8">
                <div className="grid w-full max-w-md gap-4 rounded-xl border bg-card p-5 shadow-xs sm:p-6">
                    <div className="grid gap-1">
                        <h1 className="text-lg font-semibold tracking-tight">Save your recovery codes</h1>
                        <p className="text-sm text-muted-foreground">
                            Two-factor authentication is on. If you lose your authenticator, use one of these codes to
                            log in. Each code works once.
                        </p>
                    </div>
                    <pre className="rounded-lg bg-muted p-4 text-center text-sm leading-6 whitespace-pre-wrap wrap-anywhere select-all">
                        {codes.join('\n')}
                    </pre>
                    <p className="text-sm">
                        {import.meta.env.MODE === 'demo'
                            ? 'These sample codes work only in this tab. Log out and back in to try one.'
                            : 'Save these codes in a safe place before you continue. You will only see them once.'}
                    </p>
                    <Button size="lg" className="max-sm:h-11" nativeButton={false} render={<Link href="/" replace />}>
                        I saved my codes
                    </Button>
                </div>
            </main>
        </>
    );
}
