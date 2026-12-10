import { router, usePoll } from '@inertiajs/react';
import { LoaderCircleIcon, PlayIcon, RefreshCwIcon, RotateCwIcon, SquareIcon } from 'lucide-react';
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
    const [powering, setPowering] = useState<PowerAction | null>(null);
    const [reloading, setReloading] = useState<string[]>([]);

    usePoll(10_000, { only: ['emulator'] });

    function power(action: PowerAction) {
        router.post(
            '/emulator/power',
            { action },
            {
                preserveScroll: true,
                onStart: () => setPowering(action),
                onFinish: () => setPowering(null),
            },
        );
    }

    function reload(key: string) {
        router.post(
            '/emulator/reloads',
            { target: key },
            {
                async: true,
                preserveScroll: true,
                preserveState: true,
                onStart: () => setReloading((keys) => [...keys, key]),
                onFinish: () => setReloading((keys) => keys.filter((other) => other !== key)),
            },
        );
    }

    const powerActions = can('emulator.power') && (
        <>
            <Button onClick={() => power('start')} disabled={powering !== null || emulator.service === 'running'}>
                {powering === 'start' ? <Spinner /> : <PlayIcon />}
                Start
            </Button>
            <ConfirmDialog
                trigger={
                    <Button variant="outline" disabled={powering !== null}>
                        {powering === 'restart' ? <Spinner /> : <RotateCwIcon />}
                        Restart
                    </Button>
                }
                title="Restart the emulator?"
                description="All players in the hotel are disconnected. They can log in again when the emulator is back."
                confirmLabel="Restart"
                onConfirm={() => power('restart')}
            />
            <ConfirmDialog
                trigger={
                    <Button variant="outline" disabled={powering !== null || emulator.service === 'stopped'}>
                        {powering === 'stop' ? <Spinner /> : <SquareIcon />}
                        Stop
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
                            <h2 className="font-semibold tracking-tight">Reload data</h2>
                            <p className="max-w-prose text-sm text-muted-foreground">
                                {emulator.rcon
                                    ? 'Load changes from the database into the running hotel. Players stay connected.'
                                    : 'Reloads need the control port. It does not answer right now.'}
                            </p>
                        </div>
                        <ul className="divide-y rounded-xl border bg-card shadow-xs">
                            {reloads.map((target) => (
                                <li key={target.key} className="flex items-center justify-between gap-4 px-4 py-2.5">
                                    <span className="text-sm font-medium">{target.label}</span>
                                    <Button
                                        variant="ghost"
                                        size="sm"
                                        className="-mr-2"
                                        disabled={!emulator.rcon}
                                        onClick={() => reload(target.key)}
                                        aria-label={`Reload ${target.label}`}
                                    >
                                        <RefreshCwIcon
                                            className={
                                                reloading.includes(target.key) ? 'motion-safe:animate-spin' : undefined
                                            }
                                        />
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

function Spinner() {
    return <LoaderCircleIcon className="motion-safe:animate-spin" role="status" aria-label="Working" />;
}
