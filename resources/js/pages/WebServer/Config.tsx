import { Link, router, useForm, usePage } from '@inertiajs/react';
import { ArrowLeftIcon, HistoryIcon } from 'lucide-react';
import { useEffect, useState, type FormEvent } from 'react';

import { ConfirmDialog } from '@/components/confirm-dialog';
import { FieldError } from '@/components/field-error';
import { PageHeader } from '@/components/page-header';
import { PendingLabel } from '@/components/pending-label';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { useCan } from '@/hooks/use-can';
import { formatBytes, formatUnixTime } from '@/lib/format';
import type { ConfigBackup } from '@/types';

type Props = { configured: boolean; config: string; backups: ConfigBackup[]; error: string | null };

export default function Config({ configured, config, backups, error }: Props) {
    const can = useCan();
    const editable = configured && can('webserver.manage');
    const flashError = usePage().props.error;
    const form = useForm({ config });
    const [restoring, setRestoring] = useState<string | null>(null);

    useEffect(() => {
        form.setDefaults({ config });
        form.setData('config', config);
        // Only a new config from the server resets the editor.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [config]);

    function submit(event: FormEvent) {
        event.preventDefault();
        form.put('/web-server/config', { preserveScroll: true });
    }

    function restore(name: string) {
        router.post(
            `/web-server/backups/${name}/restore`,
            {},
            {
                preserveScroll: true,
                onStart: () => setRestoring(name),
                onFinish: () => setRestoring(null),
            },
        );
    }

    return (
        <>
            <PageHeader
                title="Web server config"
                description="The whole nginx config. Saving tests it first, then loads it. When the test fails, the old config stays."
                actions={
                    <Button variant="outline" nativeButton={false} render={<Link href="/web-server" />}>
                        <ArrowLeftIcon />
                        Sites
                    </Button>
                }
            />
            {!configured ? (
                <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                    No web server config is set. Set <code className="font-mono">NGINX_CONFIG</code> in the panel
                    settings.
                </section>
            ) : error ? (
                <Alert variant="destructive">
                    <AlertTitle>The config could not be read</AlertTitle>
                    <AlertDescription>{error}</AlertDescription>
                </Alert>
            ) : (
                <div className="grid gap-8 lg:grid-cols-[minmax(0,1fr)_16rem]">
                    <form onSubmit={submit} className="grid content-start gap-3" noValidate>
                        {flashError && (
                            <Alert variant="destructive">
                                <AlertTitle>The change was not saved</AlertTitle>
                                <AlertDescription>
                                    <pre className="font-mono text-xs whitespace-pre-wrap">{flashError}</pre>
                                </AlertDescription>
                            </Alert>
                        )}
                        <label htmlFor="config" className="sr-only">
                            nginx config
                        </label>
                        <textarea
                            id="config"
                            value={form.data.config}
                            onChange={(event) => form.setData('config', event.target.value)}
                            readOnly={!editable}
                            spellCheck={false}
                            autoCapitalize="off"
                            autoComplete="off"
                            aria-invalid={form.errors.config ? true : undefined}
                            className="min-h-[60vh] w-full resize-y rounded-xl border bg-card p-4 font-mono text-xs leading-5 shadow-xs outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 aria-invalid:border-destructive"
                        />
                        <FieldError message={form.errors.config} />
                        {editable && (
                            <div className="flex justify-end gap-2">
                                <Button
                                    type="button"
                                    variant="outline"
                                    disabled={!form.isDirty || form.processing}
                                    onClick={() => form.reset()}
                                >
                                    Undo changes
                                </Button>
                                <Button type="submit" disabled={!form.isDirty || form.processing}>
                                    <PendingLabel pending={form.processing} idle="Test and save" busy="Testing" />
                                </Button>
                            </div>
                        )}
                    </form>

                    <section className="grid content-start gap-3">
                        <div className="grid gap-1">
                            <h2 className="font-semibold tracking-tight">Backups</h2>
                            <p className="text-sm text-muted-foreground">
                                The config before each change. The panel keeps the last 30.
                            </p>
                        </div>
                        {backups.length === 0 ? (
                            <p className="rounded-xl border bg-card p-4 text-sm text-muted-foreground shadow-xs">
                                No backups yet.
                            </p>
                        ) : (
                            <ul className="divide-y rounded-xl border bg-card shadow-xs">
                                {backups.map((backup) => (
                                    <li key={backup.name} className="flex items-center justify-between gap-2 px-3 py-2">
                                        <div className="grid text-sm">
                                            <span className="tabular-nums">{formatUnixTime(backup.created_at)}</span>
                                            <span className="text-xs text-muted-foreground tabular-nums">
                                                {formatBytes(backup.size)}
                                            </span>
                                        </div>
                                        {editable && (
                                            <ConfirmDialog
                                                trigger={
                                                    <Button
                                                        variant="ghost"
                                                        size="sm"
                                                        className="-mr-1"
                                                        disabled={restoring !== null}
                                                    >
                                                        <HistoryIcon />
                                                        Restore
                                                    </Button>
                                                }
                                                title="Restore this backup?"
                                                description={`The config from ${formatUnixTime(backup.created_at)} replaces the current one. It is tested first, and the current config is kept as a new backup.`}
                                                confirmLabel="Restore"
                                                onConfirm={() => restore(backup.name)}
                                            />
                                        )}
                                    </li>
                                ))}
                            </ul>
                        )}
                    </section>
                </div>
            )}
        </>
    );
}
