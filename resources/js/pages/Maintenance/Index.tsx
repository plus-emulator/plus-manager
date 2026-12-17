import { router, usePoll } from '@inertiajs/react';
import {
    ArchiveIcon,
    CloudUploadIcon,
    HardDriveIcon,
    CheckCircle2Icon,
    CircleAlertIcon,
    LoaderCircleIcon,
    RefreshCwIcon,
} from 'lucide-react';
import { useId, useState } from 'react';

import { backupOptions, restoreJobs, ScopeBadge, type BackupScope, type RestoreParts } from '@/components/backup-scope';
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
import { useCan } from '@/hooks/use-can';
import { formatBytes, formatUnixTime } from '@/lib/format';

const actionSize = 'max-sm:min-h-11 pointer-coarse:min-h-11';
const actionGroup = 'grid gap-2 max-sm:w-full min-[400px]:auto-cols-fr min-[400px]:grid-flow-col sm:w-fit';

const labels = {
    check: 'Check for updates',
    update: 'Install updates',
    backup: 'Back up now',
    restore: 'Restore database',
    assets: 'Restore assets',
    recover: 'Restore R2 backup',
};
const states = {
    running: 'In progress',
    succeeded: 'Completed',
    available: 'Updates are available',
    current: 'Everything is up to date',
    failed: 'Failed. Check the hotel and the maintenance log before trying again.',
    upload_failed: 'Saved on this server. The R2 upload failed. Check the connection and create a new backup.',
    interrupted: 'Interrupted. Check the hotel and backups before starting another job.',
    missing: 'The backup does not hold the selected data. Nothing was changed.',
};
const confirmations = {
    update: 'UPDATE',
    restore: 'RESTORE',
    assets: 'RESTORE',
};
type Job = {
    action: keyof typeof labels;
    state: keyof typeof states;
    started: number;
    scope?: BackupScope;
    parts?: RestoreParts;
};
type Backup = { id: string; bytes: number; assets: boolean; scope?: BackupScope };
type Maintenance = {
    actions?: Job['action'][];
    retention?: number;
    selective?: boolean;
    r2?: boolean;
    backups: Backup[];
    last: Job | null;
};
type Props = { configured: boolean; maintenance: Maintenance | null };
type Request = { action: Job['action']; target?: string; confirmation?: string };

function backupTime(id: string) {
    return (
        id.slice(0, 4) +
        '-' +
        id.slice(4, 6) +
        '-' +
        id.slice(6, 8) +
        ' ' +
        id.slice(9, 11) +
        ':' +
        id.slice(11, 13) +
        ':' +
        id.slice(13, 15) +
        ' UTC'
    );
}

function CreateBackup({
    maintenance,
    disabled,
    submit,
}: {
    maintenance: Maintenance;
    disabled: boolean;
    submit: (request: Request) => void;
}) {
    const [open, setOpen] = useState(false);
    const [scope, setScope] = useState<BackupScope>('all');
    const { selective, r2 } = maintenance;
    const Destination = r2 ? CloudUploadIcon : HardDriveIcon;

    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                if (next) setScope('all');
                setOpen(next);
            }}
        >
            <DialogTrigger render={<Button className={actionSize} disabled={disabled} />}>
                <ArchiveIcon />
                {labels.backup}
            </DialogTrigger>
            <DialogContent className="sm:max-w-md">
                <DialogHeader>
                    <DialogTitle>Create backup</DialogTitle>
                    <DialogDescription>Choose what to include in this backup.</DialogDescription>
                </DialogHeader>
                <fieldset className="grid gap-2">
                    <legend className="sr-only">Backup contents</legend>
                    {(['all', 'database', 'files'] as const).map((value) => {
                        const { label, description, icon: Icon } = backupOptions[value];
                        return (
                            <label
                                key={value}
                                className="flex cursor-pointer items-center gap-3 rounded-xl border p-3 transition-colors hover:bg-muted/50 has-checked:border-primary has-checked:bg-primary/5 has-focus-visible:ring-2 has-focus-visible:ring-ring has-focus-visible:ring-offset-2 has-disabled:cursor-not-allowed has-disabled:opacity-55"
                            >
                                <span
                                    className={
                                        scope === value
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
                                    type="radio"
                                    name="scope"
                                    value={value}
                                    checked={scope === value}
                                    disabled={!selective && value !== 'all'}
                                    onChange={() => setScope(value)}
                                    className="size-4 shrink-0 accent-primary"
                                />
                            </label>
                        );
                    })}
                </fieldset>
                {!selective && (
                    <p className="text-muted-foreground">
                        Update the installer and maintenance helper to back up files or the database separately.
                    </p>
                )}
                {r2 !== undefined && (
                    <div className="flex items-start gap-3 px-1">
                        <Destination className="mt-0.5 size-5 shrink-0 text-muted-foreground" />
                        <div>
                            <p className="font-medium">{r2 ? 'This server and Cloudflare R2' : 'This server'}</p>
                            {r2 && (
                                <p className="text-muted-foreground">
                                    Uploads immediately. R2 backups are protected for 7 days.
                                </p>
                            )}
                        </div>
                    </div>
                )}
                <DialogFooter>
                    <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
                    <Button
                        disabled={disabled || (!selective && scope !== 'all')}
                        onClick={() => {
                            setOpen(false);
                            submit(scope === 'all' ? { action: 'backup' } : { action: 'backup', target: scope });
                        }}
                    >
                        {backupOptions[scope].button}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}

function ConfirmJob({
    action,
    description,
    disabled,
    target,
    submit,
}: {
    action: keyof typeof confirmations;
    description: string;
    disabled: boolean;
    target?: string;
    submit: (request: Request) => void;
}) {
    const [open, setOpen] = useState(false);
    const [value, setValue] = useState('');
    const id = useId();
    const word = confirmations[action];

    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                setValue('');
                setOpen(next);
            }}
        >
            <DialogTrigger render={<Button className={actionSize} disabled={disabled} variant="outline" />}>
                {labels[action]}
            </DialogTrigger>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>{labels[action]}?</DialogTitle>
                    <DialogDescription>
                        {target && <span className="mb-2 block font-medium text-foreground">{backupTime(target)}</span>}
                        {description}
                    </DialogDescription>
                </DialogHeader>
                <div className="grid gap-2">
                    <Label htmlFor={id}>Type {word} to confirm</Label>
                    <Input
                        id={id}
                        autoComplete="off"
                        spellCheck={false}
                        value={value}
                        onChange={(event) => setValue(event.target.value)}
                    />
                </div>
                <DialogFooter>
                    <DialogClose render={<Button className={actionSize} variant="outline" />}>Cancel</DialogClose>
                    <Button
                        className={actionSize}
                        disabled={disabled || value !== word}
                        variant="destructive"
                        onClick={() => {
                            setOpen(false);
                            submit({ action, target, confirmation: value });
                        }}
                    >
                        {labels[action]}
                    </Button>
                </DialogFooter>
            </DialogContent>
        </Dialog>
    );
}

function JobStatus({ job }: { job: Job }) {
    const running = job.state === 'running';
    const name =
        job.action === 'backup'
            ? backupOptions[job.scope ?? 'all'].job
            : job.action === 'recover' && job.parts
              ? restoreJobs[job.parts]
              : labels[job.action];
    const message =
        job.state === 'upload_failed' && job.action !== 'backup'
            ? 'Stopped before applying changes. The safety backup was saved locally, but its R2 upload failed.'
            : states[job.state];
    const failed = ['upload_failed', 'failed', 'interrupted', 'missing'].includes(job.state);
    const Icon = running ? LoaderCircleIcon : failed ? CircleAlertIcon : CheckCircle2Icon;

    return (
        <section role="status" className="flex items-start gap-3 rounded-xl border bg-card p-4 text-sm shadow-xs">
            <Icon
                className={
                    running
                        ? 'size-5 shrink-0 motion-safe:animate-spin'
                        : failed
                          ? 'size-5 shrink-0 text-destructive'
                          : 'size-5 shrink-0 text-primary'
                }
            />
            <div className="grid gap-1">
                <p className="font-medium">
                    {name} · {message}
                </p>
                <p className="text-muted-foreground">Started {formatUnixTime(job.started)}</p>
            </div>
        </section>
    );
}

function StatusPoll() {
    usePoll(3_000, { only: ['maintenance'] });
    return null;
}

function Controls({ maintenance }: { maintenance: Maintenance }) {
    const can = useCan();
    const [sending, setSending] = useState(false);
    const [error, setError] = useState('');
    const { last, backups, actions, retention } = maintenance;
    const supports = (action: Job['action']) => !actions || actions.includes(action);
    const running = last?.state === 'running';
    const disabled = sending || running;

    function submit(request: Request) {
        setError('');
        setSending(true);
        router.post('/maintenance', request, {
            preserveScroll: true,
            onError: (errors) => setError(errors.target ?? errors.confirmation ?? errors.action),
            onFinish: () => setSending(false),
        });
    }

    return (
        <div className="grid gap-6">
            {error && (
                <p role="alert" className="text-sm text-destructive">
                    {error}
                </p>
            )}
            {last && <JobStatus job={last} />}
            {supports('check') && supports('update') && (
                <section className="grid gap-4 rounded-xl border bg-card p-4 shadow-xs">
                    <div className="grid gap-1">
                        <h2 className="font-semibold tracking-tight">Hotel updates</h2>
                        <p className="max-w-prose text-sm text-muted-foreground">
                            Updates can restart the hotel and replace custom game data. Manager saves a backup first.
                        </p>
                        <p className="text-sm text-muted-foreground">
                            {supports('restore')
                                ? 'Installer rollback is unavailable. Use a backup to recover data.'
                                : 'To undo an update, run plusemu-update -Rollback on the server.'}
                        </p>
                    </div>
                    {can('updates.manage') && (
                        <div className={actionGroup}>
                            <Button
                                className={actionSize}
                                disabled={disabled}
                                onClick={() => submit({ action: 'check' })}
                            >
                                <RefreshCwIcon />
                                {labels.check}
                            </Button>
                            <ConfirmJob
                                action="update"
                                disabled={disabled}
                                submit={submit}
                                description="Players may disconnect. The installer updates the hotel and may replace custom clothing and furniture data. Check your assets after the update."
                            />
                        </div>
                    )}
                </section>
            )}

            <section className="grid gap-3">
                <div className="flex flex-wrap items-end justify-between gap-3">
                    <div className="grid gap-1">
                        <h2 className="font-semibold tracking-tight">Backups and recovery</h2>
                        <p className="max-w-prose text-sm text-muted-foreground">
                            {retention
                                ? `Manager keeps the latest ${retention} manual backups. Scheduled backups are listed below.`
                                : 'Scheduled backups stay on this server for at least seven days.'}
                            {!supports('restore') && ' Restore backups from the server.'}
                        </p>
                    </div>
                    {supports('backup') && can('backups.create') && (
                        <CreateBackup maintenance={maintenance} disabled={disabled} submit={submit} />
                    )}
                </div>
                {backups.length === 0 ? (
                    <p className="rounded-xl border bg-card p-4 text-sm text-muted-foreground">No backups yet.</p>
                ) : (
                    <ul className="divide-y rounded-xl border bg-card shadow-xs">
                        {backups.map((entry) => (
                            <li key={entry.id} className="flex flex-wrap items-center justify-between gap-3 p-4">
                                <div className="grid gap-1 text-sm">
                                    <span className="flex flex-wrap items-center gap-2 font-medium tabular-nums">
                                        {backupTime(entry.id)}
                                        {entry.scope && <ScopeBadge scope={entry.scope} />}
                                    </span>
                                    <span className="text-muted-foreground">
                                        {formatBytes(entry.bytes)}
                                        {!entry.scope &&
                                            (entry.assets ? ' · Database and assets' : ' · Scheduled backup')}
                                    </span>
                                </div>
                                {(supports('restore') || supports('assets')) && can('backups.restore') && (
                                    <div className={actionGroup}>
                                        {supports('restore') && entry.scope !== 'files' && (
                                            <ConfirmJob
                                                action="restore"
                                                target={entry.id}
                                                disabled={disabled}
                                                submit={submit}
                                                description="This replaces the entire hotel database. Players lose progress since this backup. The hotel pauses while Manager backs up the current state and restores the database."
                                            />
                                        )}
                                        {supports('assets') && entry.assets && (
                                            <ConfirmJob
                                                action="assets"
                                                target={entry.id}
                                                disabled={disabled}
                                                submit={submit}
                                                description="This replaces the saved clothing and furniture files, their game data and the emulator clothing settings. It leaves newer files and the database in place."
                                            />
                                        )}
                                    </div>
                                )}
                            </li>
                        ))}
                    </ul>
                )}
            </section>
        </div>
    );
}

export default function Index({ configured, maintenance }: Props) {
    const [lastJob, setLastJob] = useState(maintenance?.last);
    if (maintenance && maintenance.last !== lastJob) {
        setLastJob(maintenance.last);
    }
    const retry = configured && (!maintenance || maintenance.last?.state === 'running');

    return (
        <>
            <PageHeader
                title="Maintenance"
                description={
                    maintenance?.actions && !maintenance.actions.includes('update')
                        ? 'Make a backup and review earlier snapshots. Updates are managed on the server.'
                        : 'Update the hotel, make backups and recover earlier data.'
                }
                actions={
                    configured && (
                        <Button
                            className={actionSize}
                            variant="outline"
                            onClick={() => router.reload({ only: ['maintenance'] })}
                        >
                            <RefreshCwIcon /> Refresh
                        </Button>
                    )
                }
            />
            {retry && <StatusPoll />}
            {maintenance ? (
                <Controls maintenance={maintenance} />
            ) : (
                <div className="grid gap-1 rounded-xl border bg-card p-5 text-sm shadow-xs">
                    <h2 className="font-medium">{configured ? 'Maintenance unavailable' : 'Connect the installer'}</h2>
                    <p className="max-w-prose text-muted-foreground">
                        {configured
                            ? 'Manager will retry automatically. If this continues, check the maintenance helper and its permissions.'
                            : 'To use updates and backups, install the maintenance helper and turn on MAINTENANCE_ENABLED in the panel settings. On Windows, also set SYSTEM_HELPER_PIPE.'}
                    </p>
                    {configured && lastJob && (
                        <>
                            <p className="mt-3 text-sm">Last known status</p>
                            <JobStatus job={lastJob} />
                        </>
                    )}
                </div>
            )}
        </>
    );
}
