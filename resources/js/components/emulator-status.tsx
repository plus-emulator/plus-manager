import type { ReactNode } from 'react';

import { cn } from '@/lib/utils';
import type { EmulatorStatus } from '@/types';

const services = {
    running: {
        label: 'Running',
        summary: 'The emulator is on. Players can connect.',
        dot: 'bg-success',
    },
    stopped: {
        label: 'Stopped',
        summary: 'The emulator is off. Players cannot connect.',
        dot: 'bg-destructive',
    },
    unknown: {
        label: 'Unknown',
        summary: 'The panel cannot read the state of the emulator service.',
        dot: 'bg-warning',
    },
} satisfies Record<EmulatorStatus['service'], { label: string; summary: string; dot: string }>;

export function StatusDot({ className }: { className: string }) {
    return <span aria-hidden className={cn('inline-block size-2 shrink-0 rounded-full', className)} />;
}

export function EmulatorStatusPanel({ emulator, actions }: { emulator: EmulatorStatus; actions?: ReactNode }) {
    const service = services[emulator.service];
    // The control port can lag behind a start, so this case swaps the summary instead of adding a line.
    const summary =
        emulator.service === 'running' && !emulator.rcon
            ? 'The emulator is on, but its control port does not answer yet.'
            : service.summary;

    return (
        <section
            aria-label="Emulator status"
            className="overflow-hidden rounded-xl border bg-card text-card-foreground shadow-xs"
        >
            <div className="flex flex-wrap items-start justify-between gap-4 px-6 py-5">
                <div className="grid gap-1">
                    <p className="flex items-center gap-2.5 text-2xl font-semibold tracking-tight">
                        <StatusDot className={cn('size-2.5', service.dot)} />
                        {service.label}
                    </p>
                    <p className="text-sm text-muted-foreground">{summary}</p>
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
        </section>
    );
}
