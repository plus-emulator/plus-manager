import { cn } from '@/lib/utils';

export function UsageBar({ used, total, label }: { used: number; total: number; label: string }) {
    const percent = total > 0 ? Math.min(100, Math.round((used / total) * 100)) : 0;

    return (
        <div
            role="meter"
            aria-label={label}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={percent}
            className="h-1.5 overflow-hidden rounded-full bg-muted"
        >
            <div
                className={cn(
                    'h-full rounded-full transition-[width] duration-500',
                    percent >= 90 ? 'bg-destructive' : percent >= 75 ? 'bg-warning' : 'bg-primary',
                )}
                style={{ width: `${percent}%` }}
            />
        </div>
    );
}
