import { cn } from '@/lib/utils';

export function PendingLabel({ pending, idle, busy }: { pending: boolean; idle: string; busy: string }) {
    return (
        <span className="grid justify-items-center">
            <span className={cn('col-start-1 row-start-1', pending && 'invisible')}>{idle}</span>
            <span className={cn('col-start-1 row-start-1', !pending && 'invisible')} aria-hidden={!pending}>
                {busy}
            </span>
        </span>
    );
}
