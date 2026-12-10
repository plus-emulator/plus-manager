import { Link, router, usePoll } from '@inertiajs/react';
import { FileTextIcon, LoaderCircleIcon, PlayIcon, RotateCwIcon, SquareIcon } from 'lucide-react';
import { useState, type ReactNode } from 'react';

import { ConfirmDialog } from '@/components/confirm-dialog';
import { PageHeader } from '@/components/page-header';
import { ServiceStateLabel } from '@/components/status-dot';
import { Button } from '@/components/ui/button';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { UsageBar } from '@/components/usage-bar';
import { useCan } from '@/hooks/use-can';
import { formatBytes, formatUptime } from '@/lib/format';
import type { HotelService, Resources } from '@/types';

type Props = { services: HotelService[]; resources: Resources };

type PowerAction = 'start' | 'stop' | 'restart';

export default function Index({ services, resources }: Props) {
    const can = useCan();
    const [busy, setBusy] = useState<{ name: string; action: PowerAction } | null>(null);

    usePoll(10_000, { only: ['services', 'resources'] });

    function power(service: HotelService, action: PowerAction) {
        router.post(
            `/server/services/${service.name}/power`,
            { action },
            {
                preserveScroll: true,
                onStart: () => setBusy({ name: service.name, action }),
                onFinish: () => setBusy(null),
            },
        );
    }

    const usedMemory = resources.memory.total - resources.memory.available;

    return (
        <>
            <PageHeader title="Server" description="See how busy the server is, and start or stop hotel services." />
            <div className="grid gap-8">
                <section aria-label="Resources" className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
                    <Tile label="Load" detail={`${resources.cpus} CPU cores`}>
                        <span className="tabular-nums">{resources.load[0].toFixed(2)}</span>
                        <span className="text-sm font-normal text-muted-foreground tabular-nums">
                            {' '}
                            {resources.load[1].toFixed(2)} · {resources.load[2].toFixed(2)}
                        </span>
                    </Tile>
                    <Tile
                        label="Memory"
                        detail={`${formatBytes(resources.memory.available)} free of ${formatBytes(resources.memory.total)}`}
                        meter={<UsageBar used={usedMemory} total={resources.memory.total} label="Memory used" />}
                    >
                        <span className="tabular-nums">{formatBytes(usedMemory)}</span>
                    </Tile>
                    {resources.disks
                        .filter((disk) => disk.mount === '/')
                        .map((disk) => (
                            <Tile
                                key={disk.mount}
                                label="Disk"
                                detail={`${formatBytes(disk.available)} free of ${formatBytes(disk.size)}`}
                                meter={<UsageBar used={disk.used} total={disk.size} label="Disk used" />}
                            >
                                <span className="tabular-nums">{formatBytes(disk.used)}</span>
                            </Tile>
                        ))}
                    <Tile label="Uptime" detail="Since the last server start">
                        <span className="tabular-nums">{formatUptime(resources.uptime)}</span>
                    </Tile>
                </section>

                {resources.disks.length > 1 && (
                    <section className="grid gap-3">
                        <h2 className="font-semibold tracking-tight">Disks</h2>
                        <ul className="divide-y rounded-xl border bg-card shadow-xs">
                            {resources.disks.map((disk) => (
                                <li key={disk.mount} className="grid gap-2 px-4 py-3">
                                    <div className="flex items-baseline justify-between gap-4 text-sm">
                                        <span className="font-medium">{disk.mount}</span>
                                        <span className="text-muted-foreground tabular-nums">
                                            {formatBytes(disk.available)} free of {formatBytes(disk.size)}
                                        </span>
                                    </div>
                                    <UsageBar used={disk.used} total={disk.size} label={`${disk.mount} used`} />
                                </li>
                            ))}
                        </ul>
                    </section>
                )}

                <section className="grid gap-3">
                    <div className="grid gap-1">
                        <h2 className="font-semibold tracking-tight">Services</h2>
                        <p className="max-w-prose text-sm text-muted-foreground">
                            The programs that run the hotel. Stopping one stops everything that needs it.
                        </p>
                    </div>
                    {services.length === 0 ? (
                        <p className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                            No services are set. Add them to <code className="font-mono">SERVICES</code> in the panel
                            settings, as <code className="font-mono">name=Label</code> pairs.
                        </p>
                    ) : (
                        <div className="rounded-xl border bg-card shadow-xs">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>Service</TableHead>
                                        <TableHead>State</TableHead>
                                        <TableHead className="text-right">
                                            <span className="sr-only">Actions</span>
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {services.map((service) => {
                                        const working = busy?.name === service.name ? busy.action : null;

                                        return (
                                            <TableRow key={service.name}>
                                                <TableCell>
                                                    <div className="font-medium">{service.label}</div>
                                                    <div className="font-mono text-xs text-muted-foreground">
                                                        {service.name}
                                                    </div>
                                                </TableCell>
                                                <TableCell>
                                                    <ServiceStateLabel state={service.state} />
                                                </TableCell>
                                                <TableCell className="text-right">
                                                    <div className="-mr-2 flex justify-end gap-1">
                                                        {can('services.power') && (
                                                            <>
                                                                <Button
                                                                    variant="ghost"
                                                                    size="sm"
                                                                    disabled={
                                                                        busy !== null || service.state === 'running'
                                                                    }
                                                                    onClick={() => power(service, 'start')}
                                                                >
                                                                    {working === 'start' ? <Spinner /> : <PlayIcon />}
                                                                    Start
                                                                </Button>
                                                                <ConfirmDialog
                                                                    trigger={
                                                                        <Button
                                                                            variant="ghost"
                                                                            size="sm"
                                                                            disabled={busy !== null}
                                                                        >
                                                                            {working === 'restart' ? (
                                                                                <Spinner />
                                                                            ) : (
                                                                                <RotateCwIcon />
                                                                            )}
                                                                            Restart
                                                                        </Button>
                                                                    }
                                                                    title={`Restart ${service.label}?`}
                                                                    description={`${service.label} stops for a moment. Everything that needs it stops working until it is back.`}
                                                                    confirmLabel="Restart"
                                                                    onConfirm={() => power(service, 'restart')}
                                                                />
                                                                <ConfirmDialog
                                                                    trigger={
                                                                        <Button
                                                                            variant="ghost"
                                                                            size="sm"
                                                                            disabled={
                                                                                busy !== null ||
                                                                                service.state === 'stopped'
                                                                            }
                                                                        >
                                                                            {working === 'stop' ? (
                                                                                <Spinner />
                                                                            ) : (
                                                                                <SquareIcon />
                                                                            )}
                                                                            Stop
                                                                        </Button>
                                                                    }
                                                                    title={`Stop ${service.label}?`}
                                                                    description={`Everything that needs ${service.label} stops working until you start it again.`}
                                                                    confirmLabel="Stop"
                                                                    onConfirm={() => power(service, 'stop')}
                                                                />
                                                            </>
                                                        )}
                                                        {can('services.logs') && (
                                                            <Button
                                                                variant="ghost"
                                                                size="sm"
                                                                render={
                                                                    <Link
                                                                        href={`/server/services/${service.name}/logs`}
                                                                    />
                                                                }
                                                                nativeButton={false}
                                                            >
                                                                <FileTextIcon />
                                                                Log
                                                            </Button>
                                                        )}
                                                    </div>
                                                </TableCell>
                                            </TableRow>
                                        );
                                    })}
                                </TableBody>
                            </Table>
                        </div>
                    )}
                </section>
            </div>
        </>
    );
}

function Tile({
    label,
    detail,
    meter,
    children,
}: {
    label: string;
    detail: string;
    meter?: ReactNode;
    children: ReactNode;
}) {
    return (
        <div className="grid content-start gap-2 rounded-xl border bg-card px-4 py-3.5 shadow-xs">
            <p className="text-sm text-muted-foreground">{label}</p>
            <p className="text-xl font-semibold tracking-tight">{children}</p>
            {meter}
            <p className="text-xs text-muted-foreground">{detail}</p>
        </div>
    );
}

function Spinner() {
    return <LoaderCircleIcon className="motion-safe:animate-spin" role="status" aria-label="Working" />;
}
