import { router } from '@inertiajs/react';
import { LockIcon, RefreshCwIcon } from 'lucide-react';
import { useState } from 'react';

import { ScopeBadge } from '@/components/backup-scope';
import { ConfirmDialog } from '@/components/confirm-dialog';
import { PageHeader } from '@/components/page-header';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';
import { Skeleton } from '@/components/ui/skeleton';
import { useCan } from '@/hooks/use-can';
import { formatBytes, formatUnixTime } from '@/lib/format';

type Backup = { id: string; bytes: number; uploaded: number; protected: boolean; legacy?: boolean };
type Props = { configured: boolean; bucket: string | null; nightly: boolean; backups?: Backup[] | null };

function LoadingBackups() {
    return (
        <div role="status" className="divide-y rounded-xl border bg-card shadow-xs">
            <span className="sr-only">Loading R2 backups</span>
            {[0, 1, 2, 3].map((row) => (
                <div
                    key={row}
                    aria-hidden="true"
                    className="flex flex-wrap items-center justify-between gap-3 p-4 [&_*]:motion-reduce:animate-none"
                >
                    <div className="grid w-64 max-w-full gap-2">
                        <Skeleton className="h-4 w-4/5" />
                        <Skeleton className="h-4" />
                    </div>
                    <div className="flex flex-wrap items-center gap-3">
                        <Skeleton className="h-8 w-28" />
                        <Skeleton className="h-4 w-52" />
                    </div>
                </div>
            ))}
        </div>
    );
}

function Recovery({ backup, bucket, nightly }: { backup: Backup; bucket: string; nightly: boolean }) {
    const { id } = backup;
    const windows = id.length === 19;
    const remote = `r2:${bucket}/plusemu/${id}.tar`;
    const command = nightly
        ? `sudo plusemu-recover ${id}`
        : windows
          ? `& "$env:ProgramData/PlusEMU/rclone.exe" --config "$env:ProgramData/PlusEMU/r2.conf" copyto ${remote} "$env:ProgramData/PlusEMU/backups/${id}.tar" --immutable`
          : `sudo /usr/local/lib/plusemu/rclone --config /etc/plusemu/r2.conf copyto ${remote} /var/backups/plusemu/${id}.tar --immutable`;
    return (
        <Dialog>
            <DialogTrigger render={<Button variant="outline" />}>Recovery steps</DialogTrigger>
            <DialogContent className="min-w-0">
                <DialogHeader>
                    <DialogTitle>Recover {id}</DialogTitle>
                    <DialogDescription>
                        Run this on the hotel server {windows ? 'in Administrator PowerShell' : 'with sudo'}. It
                        retrieves a private copy and leaves the running hotel unchanged.
                    </DialogDescription>
                </DialogHeader>
                <code className="select-all rounded-lg bg-muted p-3 text-xs break-all">{command}</code>
                <p className="text-sm">
                    Keep the files private. They contain passwords and player data. Make a fresh backup before replacing
                    any files or importing the database.
                </p>
                {!nightly && (
                    <a
                        className="text-sm underline"
                        href="https://github.com/plus-emulator/plusemu-installer#local-files-and-recovery"
                        target="_blank"
                        rel="noreferrer"
                    >
                        Open the restore guide
                    </a>
                )}
            </DialogContent>
        </Dialog>
    );
}

export default function Index({ configured, backups, bucket, nightly }: Props) {
    const can = useCan();
    const [busy, setBusy] = useState(false);
    const [refreshing, setRefreshing] = useState(false);
    const loading = configured && backups === undefined;

    function refresh() {
        setRefreshing(true);
        router.reload({ only: ['backups', 'status', 'error'], onFinish: () => setRefreshing(false) });
    }

    function remove(id: string) {
        setBusy(true);
        router.delete(`/backups/${id}`, {
            only: ['backups', 'status', 'error'],
            preserveScroll: true,
            onFinish: () => setBusy(false),
        });
    }

    return (
        <>
            <PageHeader
                title="R2 backups"
                description="Manager protects each backup for seven days after upload. Deleting a backup here leaves the local copy on the server."
                actions={
                    configured && (
                        <Button variant="outline" disabled={busy || refreshing} onClick={refresh}>
                            <RefreshCwIcon className={refreshing ? 'motion-safe:animate-spin' : undefined} />
                            {refreshing ? 'Refreshing' : 'Refresh'}
                        </Button>
                    )
                }
            />
            {loading ? (
                <LoadingBackups />
            ) : backups?.length ? (
                <ul className="divide-y rounded-xl border bg-card shadow-xs">
                    {backups.map((backup) => (
                        <li key={backup.id} className="flex flex-wrap items-center justify-between gap-3 p-4 text-sm">
                            <div className="grid min-w-0 gap-1">
                                <span className="font-medium break-all tabular-nums">
                                    {backup.id}
                                    {!backup.legacy && '.tar'}
                                </span>
                                <span className="flex flex-wrap items-center gap-2 text-muted-foreground">
                                    {backup.id.endsWith('-files') && <ScopeBadge scope="files" />}
                                    {backup.id.endsWith('-database') && <ScopeBadge scope="database" />}
                                    Uploaded {formatUnixTime(backup.uploaded)} · {formatBytes(backup.bytes)}
                                </span>
                            </div>
                            <div className="flex flex-wrap items-center gap-3">
                                {bucket && can('backups.restore') && (
                                    <Recovery backup={backup} bucket={bucket} nightly={nightly} />
                                )}
                                {backup.protected ? (
                                    <span className="flex items-center gap-2 text-muted-foreground">
                                        <LockIcon className="size-4" />
                                        Protected until {formatUnixTime(backup.uploaded + 7 * 86400)}
                                    </span>
                                ) : backup.legacy ? (
                                    <span className="text-muted-foreground">Read only</span>
                                ) : (
                                    can('backups.delete') && (
                                        <ConfirmDialog
                                            trigger={
                                                <Button variant="outline" disabled={busy || refreshing}>
                                                    Delete
                                                </Button>
                                            }
                                            title="Delete this R2 backup?"
                                            description={`This permanently deletes ${backup.id}.tar from Cloudflare R2.`}
                                            confirmLabel="Delete backup"
                                            onConfirm={() => remove(backup.id)}
                                        />
                                    )
                                )}
                            </div>
                        </li>
                    ))}
                </ul>
            ) : (
                <p className="rounded-xl border bg-card p-4 text-sm text-muted-foreground">
                    {!configured
                        ? 'Run plusemu-update --setup-backups with sudo on Linux or plusemu-update -SetupBackups in Administrator PowerShell on Windows.'
                        : backups
                          ? 'No backups in this bucket yet.'
                          : 'Could not list backups. Check rclone, the bucket name and the R2 credentials, then refresh.'}
                </p>
            )}
        </>
    );
}
