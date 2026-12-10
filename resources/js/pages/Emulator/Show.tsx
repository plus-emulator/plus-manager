import { router, usePoll } from '@inertiajs/react';
import { PlayIcon, RefreshCwIcon, RotateCwIcon, SquareIcon } from 'lucide-react';
import { useState } from 'react';

import { ConfirmDialog } from '@/components/confirm-dialog';
import { EmulatorStatusPanel } from '@/components/emulator-status';
import { PageHeader } from '@/components/page-header';
import { Button } from '@/components/ui/button';
import { useCan } from '@/hooks/use-can';
import type { EmulatorStatus, ReloadTarget } from '@/types';

type Props = { emulator: EmulatorStatus; reloads: ReloadTarget[] };

type PowerAction = 'start' | 'stop' | 'restart';

export default function Show({ emulator, reloads }: Props) {
    const can = useCan();
    const [busy, setBusy] = useState<string | null>(null);

    usePoll(10_000, { only: ['emulator'] });

    function send(url: string, data: Record<string, string>, key: string) {
        router.post(url, data, {
            preserveScroll: true,
            onStart: () => setBusy(key),
            onFinish: () => setBusy(null),
        });
    }

    const power = (action: PowerAction) => send('/emulator/power', { action }, action);

    const powerActions = can('emulator.power') && (
        <>
            <Button onClick={() => power('start')} disabled={busy !== null || emulator.service === 'running'}>
                <PlayIcon />
                {busy === 'start' ? 'Starting...' : 'Start'}
            </Button>
            <ConfirmDialog
                trigger={
                    <Button variant="outline" disabled={busy !== null}>
                        <RotateCwIcon />
                        {busy === 'restart' ? 'Restarting...' : 'Restart'}
                    </Button>
                }
                title="Restart the emulator?"
                description="All players in the hotel are disconnected. They can log in again when the emulator is back."
                confirmLabel="Restart"
                onConfirm={() => power('restart')}
            />
            <ConfirmDialog
                trigger={
                    <Button variant="outline" disabled={busy !== null || emulator.service === 'stopped'}>
                        <SquareIcon />
                        {busy === 'stop' ? 'Stopping...' : 'Stop'}
                    </Button>
                }
                title="Stop the emulator?"
                description="All players in the hotel are disconnected. Nobody can log in until you start it again."
                confirmLabel="Stop"
                onConfirm={() => power('stop')}
            />
        </>
    );

    return (
        <>
            <PageHeader title="Emulator" description="See the state of the hotel server and control it." />
            <div className="grid gap-8">
                <EmulatorStatusPanel emulator={emulator} actions={powerActions || undefined} />

                {can('emulator.reload') && (
                    <section className="grid gap-3">
                        <div className="grid gap-1">
                            <h2 className="font-semibold">Reload data</h2>
                            <p className="text-sm text-muted-foreground">
                                Load changes from the database into the running hotel. Players stay connected.
                            </p>
                        </div>
                        {!emulator.rcon && (
                            <p className="text-sm text-muted-foreground">
                                Reloads need the control port. It does not answer right now.
                            </p>
                        )}
                        <ul className="divide-y rounded-xl border bg-card">
                            {reloads.map((reload) => (
                                <li key={reload.key} className="flex items-center justify-between gap-4 px-4 py-2.5">
                                    <span className="text-sm font-medium">{reload.label}</span>
                                    <Button
                                        variant="ghost"
                                        size="sm"
                                        disabled={busy !== null || !emulator.rcon}
                                        onClick={() => send('/emulator/reloads', { target: reload.key }, reload.key)}
                                        aria-label={`Reload ${reload.label}`}
                                    >
                                        <RefreshCwIcon className={busy === reload.key ? 'animate-spin' : undefined} />
                                        Reload
                                    </Button>
                                </li>
                            ))}
                        </ul>
                    </section>
                )}
            </div>
        </>
    );
}
