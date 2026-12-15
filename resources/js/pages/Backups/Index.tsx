import { router } from '@inertiajs/react';
import { LockIcon, RefreshCwIcon } from 'lucide-react';
import { useId, useState } from 'react';

import { restoreOptions, ScopeBadge, type RestorePart } from '@/components/backup-scope';
import { ConfirmDialog } from '@/components/confirm-dialog';
import { PageHeader } from '@/components/page-header';
import { Button } from '@/components/ui/button';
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
import { Skeleton } from '@/components/ui/skeleton';
import { useCan } from '@/hooks/use-can';
import { formatBytes, formatUnixTime } from '@/lib/format';

type Backup = { id: string; bytes: number; uploaded: number; protected: boolean; legacy?: boolean };
type Props = {
    configured: boolean;
    restore: boolean;
    bucket: string | null;
    nightly: boolean;
    backups?: Backup[] | null;
};

const installerArchive = /^\d{8}-\d{6}-\d{9}(-database|-files)?$/;
const restoreWord = 'RESTORE';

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

function Restore({ backup, disabled }: { backup: Backup; disabled: boolean }) {
    const { id } = backup;
    const held: RestorePart[] = id.endsWith('-database')
        ? ['database']
        : id.endsWith('-files')
          ? ['assets']
          : ['database', 'assets'];
    const single = held.length === 1;
    const [open, setOpen] = useState(false);
    const [chosen, setChosen] = useState<RestorePart[]>([]);
    const [word, setWord] = useState('');
    const [password, setPassword] = useState('');
    const [error, setError] = useState('');
    const [sending, setSending] = useState(false);
    const wordId = useId();
    const passwordId = useId();
    const selected = single ? held : chosen;
    const parts = selected.length === 2 ? 'all' : selected[0];

    function submit() {
        setError('');
        setSending(true);
        router.post(
            `/backups/${id}/restores`,
            { parts, confirmation: word, current_password: password },
            {
                preserveScroll: true,
                onSuccess: () => setOpen(false),
                onError: (errors) =>
                    setError(
                        errors.parts ??
                            errors.confirmation ??
                            errors.current_password ??
                            'Could not start the restore. Try again.',
                    ),
                onFinish: () => {
                    setSending(false);
                    setPassword('');
                },
            },
        );
    }

    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                setChosen([]);
                setWord('');
                setPassword('');
                setError('');
                setOpen(next);
            }}
        >
            <DialogTrigger render={<Button variant="outline" disabled={disabled} />}>Restore</DialogTrigger>
            <DialogContent className="min-w-0 sm:max-w-md">
                <DialogHeader>
                    <DialogTitle>Restore this backup?</DialogTitle>
                    <DialogDescription>
                        <span className="mb-2 block font-medium break-all text-foreground tabular-nums">{id}.tar</span>
                        Manager downloads the backup from R2, pauses the hotel and saves a safety backup. Then it
                        replaces the data you choose. Players are disconnected.
                    </DialogDescription>
                </DialogHeader>
                <fieldset className="grid gap-2">
                    <legend className="mb-2 text-sm font-medium">
                        {single ? 'This backup holds' : 'Choose what to restore'}
                    </legend>
                    {held.map((part) => {
                        const { label, description, icon: Icon } = restoreOptions[part];
                        const checked = selected.includes(part);
                        return (
                            <label
                                key={part}
                                className="flex cursor-pointer items-center gap-3 rounded-xl border p-3 transition-colors hover:bg-muted/50 has-checked:border-primary has-checked:bg-primary/5 has-focus-visible:ring-2 has-focus-visible:ring-ring has-focus-visible:ring-offset-2 has-disabled:cursor-default"
                            >
                                <span
                                    className={
                                        checked
                                            ? 'rounded-lg bg-primary/10 p-2 text-primary'
                                            : 'rounded-lg bg-muted p-2 text-muted-foreground'
                                    }
                                >
                                    <Icon className="size-5" />
                                </span>
                                <span className="grid flex-1 gap-0.5">
                                    <span className="font-medium">{label}</span>
                                    <span className="text-sm leading-snug text-muted-foreground">{description}</span>
                                </span>
                                <input
                                    type="checkbox"
                                    checked={checked}
                                    disabled={single}
                                    onChange={(event) =>
                                        setChosen(
                                            held.filter((other) =>
                                                other === part ? event.target.checked : chosen.includes(other),
                                            ),
                                        )
                                    }
                                    className="size-4 shrink-0 accent-primary"
                                />
                            </label>
                        );
                    })}
                </fieldset>
                {!single && (
                    <p className="text-sm text-muted-foreground">
                        Scheduled backups hold no asset files. If the backup lacks a part you chose, Manager changes
                        nothing.
                    </p>
                )}
                <div className="grid gap-2">
                    <Label htmlFor={wordId}>Type {restoreWord} to confirm</Label>
                    <Input
                        id={wordId}
                        autoComplete="off"
                        spellCheck={false}
                        value={word}
                        onChange={(event) => setWord(event.target.value)}
                    />
                </div>
                <div className="grid gap-2">
                    <Label htmlFor={passwordId}>Your current password</Label>
                    <Input
                        id={passwordId}
                        type="password"
                        autoComplete="current-password"
                        value={password}
                        onChange={(event) => setPassword(event.target.value)}
                    />
                </div>
                {error && (
                    <p role="alert" className="text-sm text-destructive">
                        {error}
                    </p>
                )}
                <DialogFooter>
                    <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
                    <Button
                        variant="destructive"
                        disabled={sending || !parts || word !== restoreWord || !password}
                        onClick={submit}
                    >
                        {sending ? 'Starting' : 'Restore backup'}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}

export default function Index({ configured, restore, backups, bucket, nightly }: Props) {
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
                description={
                    'Manager protects each backup for seven days after upload. Deleting a backup here leaves the local copy on the server.' +
                    (restore ? ' Choose Restore to bring back the database or the assets from a backup.' : '')
                }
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
                                {can('backups.restore') &&
                                    (restore && installerArchive.test(backup.id) ? (
                                        <Restore backup={backup} disabled={busy || refreshing} />
                                    ) : (
                                        bucket && <Recovery backup={backup} bucket={bucket} nightly={nightly} />
                                    ))}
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
