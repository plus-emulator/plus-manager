import type { ReactNode } from 'react';

import { cn } from '@/lib/utils';
import type { EmulatorStatus } from '@/types';

const services = {
    running: {
        label: 'Running',
        summary: 'The emulator is on. Players can connect.',
        dot: 'bg-success',
        bar: 'bg-success',
    },
    stopped: {
        label: 'Stopped',
        summary: 'The emulator is off. Players cannot connect.',
        dot: 'bg-destructive',
        bar: 'bg-destructive',
    },
    unknown: {
        label: 'Unknown',
        summary: 'The panel cannot read the state of the emulator service.',
        dot: 'bg-warning',
        bar: 'bg-warning',
    },
} satisfies Record<EmulatorStatus['service'], { label: string; summary: string; dot: string; bar: string }>;

export function StatusDot({ className }: { className: string }) {
    return <span aria-hidden className={cn('inline-block size-2 shrink-0 rounded-full', className)} />;
}

export function EmulatorStatusPanel({ emulator, actions }: { emulator: EmulatorStatus; actions?: ReactNode }) {
    const service = services[emulator.service];

    return (
        <section
            aria-label="Emulator status"
            className="relative overflow-hidden rounded-xl border bg-card text-card-foreground"
        >
            <span aria-hidden className={cn('absolute inset-y-0 left-0 w-1', service.bar)} />
            <div className="flex flex-wrap items-start justify-between gap-4 p-5 pl-6">
                <div className="grid gap-1">
                    <p className="flex items-center gap-2.5 text-2xl font-semibold tracking-tight">
                        <span className="relative flex size-2.5">
                            {emulator.service === 'running' && (
                                <span className="absolute inline-flex size-full animate-ping rounded-full bg-success opacity-50 motion-reduce:hidden" />
                            )}
                            <StatusDot className={cn('size-2.5', service.dot)} />
                        </span>
                        {service.label}
                    </p>
                    <p className="text-sm text-muted-foreground">{service.summary}</p>
                </div>
                {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
            </div>
            <dl className="grid border-t text-sm sm:grid-cols-2">
                <div className="flex items-center justify-between gap-4 px-6 py-3 sm:border-r">
                    <dt className="text-muted-foreground">Service</dt>
                    <dd className="flex items-center gap-2 font-medium">
                        <StatusDot className={service.dot} />
                        {service.label}
                    </dd>
                </div>
                <div className="flex items-center justify-between gap-4 border-t px-6 py-3 sm:border-t-0">
                    <dt className="text-muted-foreground">Control port</dt>
                    <dd className="flex items-center gap-2 font-medium">
                        <StatusDot className={emulator.rcon ? 'bg-success' : 'bg-warning'} />
                        {emulator.rcon ? 'Answers' : 'No answer'}
                    </dd>
                </div>
            </dl>
            {emulator.service === 'running' && !emulator.rcon && (
                <p className="border-t bg-muted/50 px-6 py-3 text-sm text-muted-foreground">
                    The emulator runs, but its control port does not answer. Reloads and plugin changes do not work
                    until it answers. It can take a moment after a start.
                </p>
            )}
        </section>
    );
}
