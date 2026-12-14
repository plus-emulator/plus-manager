import { router, usePoll } from '@inertiajs/react';
import { ArchiveIcon, CheckCircle2Icon, CircleAlertIcon, LoaderCircleIcon, RefreshCwIcon } from 'lucide-react';
import { useId, useState } from 'react';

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
};
const states = {
    running: 'In progress',
    succeeded: 'Completed',
    available: 'Updates are available',
    current: 'Everything is up to date',
    failed: 'Failed. Check the hotel and the maintenance log before trying again.',
    interrupted: 'Interrupted. Check the hotel and backups before starting another job.',
};
const confirmations = {
    update: 'UPDATE',
    restore: 'RESTORE',
    assets: 'RESTORE',
};
type Job = { action: keyof typeof labels; state: keyof typeof states; started: number };
type Backup = { id: string; bytes: number; assets: boolean };
type Maintenance = { actions?: Job['action'][]; retention?: number; backups: Backup[]; last: Job | null };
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
    const failed = job.state === 'failed' || job.state === 'interrupted';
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
                    {labels[job.action]} · {states[job.state]}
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
                            Installer rollback is unavailable. Use a backup to recover data.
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
                                ? `Manager keeps the latest ${retention} manual backups. Scheduled backups are listed separately by time.`
                                : 'Scheduled backups stay on this server for at least seven days. Manager backups also include clothing and furniture files.'}
                            {!supports('restore') && ' Restore backups from the server.'}
                        </p>
                    </div>
                    {supports('backup') && can('backups.create') && (
                        <Button className={actionSize} disabled={disabled} onClick={() => submit({ action: 'backup' })}>
                            <ArchiveIcon />
                            {labels.backup}
                        </Button>
                    )}
                </div>
                {backups.length === 0 ? (
                    <p className="rounded-xl border bg-card p-4 text-sm text-muted-foreground">No backups yet.</p>
                ) : (
                    <ul className="divide-y rounded-xl border bg-card shadow-xs">
                        {backups.map((entry) => (
                            <li key={entry.id} className="flex flex-wrap items-center justify-between gap-3 p-4">
                                <div className="grid gap-1 text-sm">
                                    <span className="font-medium tabular-nums">{backupTime(entry.id)}</span>
                                    <span className="text-muted-foreground">
                                        {formatBytes(entry.bytes)} ·{' '}
                                        {entry.assets
                                            ? 'Database and assets'
                                            : retention
                                              ? 'Scheduled backup'
                                              : 'Database'}
                                    </span>
                                </div>
                                {supports('restore') && can('backups.restore') && (
                                    <div className={actionGroup}>
                                        <ConfirmJob
                                            action="restore"
                                            target={entry.id}
                                            disabled={disabled}
                                            submit={submit}
                                            description="This replaces the entire hotel database. Players lose progress since this backup. The hotel pauses while Manager backs up the current state and restores the database."
                                        />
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
                            : 'To use updates and backups, install the Linux maintenance helper and turn on MAINTENANCE_ENABLED in the panel settings.'}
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
