import { cn } from '@/lib/utils';
import type { ServiceState } from '@/types';

export const serviceStates = {
    running: { label: 'Running', dot: 'bg-success' },
    stopped: { label: 'Stopped', dot: 'bg-destructive' },
    unknown: { label: 'Unknown', dot: 'bg-warning' },
} satisfies Record<ServiceState, { label: string; dot: string }>;

export function ServiceStateLabel({ state }: { state: ServiceState }) {
    const { label, dot } = serviceStates[state];

    return (
        <span className="inline-flex items-center gap-2">
            <span aria-hidden className={cn('inline-block size-2 shrink-0 rounded-full', dot)} />
            {label}
        </span>
    );
}
