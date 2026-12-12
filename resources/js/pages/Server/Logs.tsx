import { Link, router } from '@inertiajs/react';
import { ArrowLeftIcon, RefreshCwIcon } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import { PageHeader } from '@/components/page-header';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';

type Props = { service: { name: string; label: string }; log: string; read_error: string | null };

export default function Logs({ service, log, read_error }: Props) {
    const [loading, setLoading] = useState(false);
    const output = useRef<HTMLPreElement>(null);

    useEffect(() => {
        output.current?.scrollTo({ top: output.current.scrollHeight });
    }, [log]);

    function refresh() {
        router.reload({
            only: ['log', 'read_error'],
            onStart: () => setLoading(true),
            onFinish: () => setLoading(false),
        });
    }

    return (
        <>
            <PageHeader
                title={`${service.label} log`}
                description="The last 200 lines, newest at the bottom."
                actions={
                    <>
                        <Button variant="outline" render={<Link href="/server" />} nativeButton={false}>
                            <ArrowLeftIcon />
                            Server
                        </Button>
                        <Button onClick={refresh} disabled={loading}>
                            <RefreshCwIcon className={loading ? 'motion-safe:animate-spin' : undefined} />
                            Refresh
                        </Button>
                    </>
                }
            />
            {read_error ? (
                <Alert variant="destructive">
                    <AlertTitle>The log could not be read</AlertTitle>
                    <AlertDescription>{read_error}</AlertDescription>
                </Alert>
            ) : (
                <pre
                    ref={output}
                    tabIndex={0}
                    aria-label={`${service.label} log`}
                    className="max-h-[70vh] overflow-auto rounded-xl border bg-card p-4 font-mono text-xs leading-5 whitespace-pre-wrap shadow-xs"
                >
                    {log === '' ? 'The log is empty.' : log}
                </pre>
            )}
        </>
    );
}
