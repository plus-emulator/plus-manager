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

const labels = {
    check: 'Check for updates',
    update: 'Install updates',
    rollback: 'Roll back',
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
    rollback: 'ROLLBACK',
    restore: 'RESTORE',
    assets: 'RESTORE',
};
type Job = { action: keyof typeof labels; state: keyof typeof states; started: number };
type Backup = { id: string; bytes: number; assets: boolean };
type Maintenance = { backups: Backup[]; rollback: string | null; last: Job | null };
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
            <DialogTrigger render={<Button disabled={disabled} variant="outline" />}>{labels[action]}</DialogTrigger>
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
                    <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
                    <Button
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
    const { last, backups, rollback } = maintenance;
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
        <div className="grid gap-6 max-sm:**:data-[slot=button]:min-h-11 pointer-coarse:**:data-[slot=button]:min-h-11">
            {error && (
                <p role="alert" className="text-sm text-destructive">
                    {error}
                </p>
            )}
            {last && <JobStatus job={last} />}
            <section className="grid gap-4 rounded-xl border bg-card p-4 shadow-xs">
                <div className="grid gap-1">
                    <h2 className="font-semibold tracking-tight">Hotel updates</h2>
                    <p className="max-w-prose text-sm text-muted-foreground">
                        Updates can restart the hotel and replace custom game data. Manager saves a backup first.
                    </p>
                    <p className="text-sm text-muted-foreground">
                        {rollback ? 'Latest rollback point · ' + backupTime(rollback) : 'Rollback is unavailable.'}
                    </p>
                </div>
                {can('updates.manage') && (
                    <div className="flex flex-wrap gap-2">
                        <Button disabled={disabled} onClick={() => submit({ action: 'check' })}>
                            <RefreshCwIcon />
                            {labels.check}
                        </Button>
                        <ConfirmJob
                            action="update"
                            disabled={disabled}
                            submit={submit}
                            description="Players may disconnect. The installer updates the hotel and may replace custom clothing and furniture data. Check your assets after the update."
                        />
                        {rollback && (
                            <ConfirmJob
                                key={rollback}
                                action="rollback"
                                target={rollback}
                                disabled={disabled}
                                submit={submit}
                                description="The installer restores the latest update snapshot, including the database. Players lose progress since that snapshot. The hotel restarts."
                            />
                        )}
                    </div>
                )}
            </section>

            <section className="grid gap-3">
                <div className="flex flex-wrap items-end justify-between gap-3">
                    <div className="grid gap-1">
                        <h2 className="font-semibold tracking-tight">Backups and recovery</h2>
                        <p className="max-w-prose text-sm text-muted-foreground">
                            The installer keeps the latest seven backups on this server. Manager backups also include
                            clothing and furniture files.
                        </p>
                    </div>
                    {can('backups.create') && (
                        <Button disabled={disabled} onClick={() => submit({ action: 'backup' })}>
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
                                        {formatBytes(entry.bytes)} · {entry.assets ? 'Database and assets' : 'Database'}
                                    </span>
                                </div>
                                {can('backups.restore') && (
                                    <div className="flex flex-wrap gap-2">
                                        <ConfirmJob
                                            action="restore"
                                            target={entry.id}
                                            disabled={disabled}
                                            submit={submit}
                                            description="This replaces the entire hotel database. Players lose progress since this backup. The hotel pauses while Manager backs up the current state and restores the database."
                                        />
                                        {entry.assets && (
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
                description="Update the hotel, make backups and recover earlier data."
                actions={
                    configured && (
                        <Button variant="outline" onClick={() => router.reload({ only: ['maintenance'] })}>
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
