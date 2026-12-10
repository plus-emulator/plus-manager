import { ArrowDownIcon, ArrowUpIcon } from 'lucide-react';
import type { ReactNode } from 'react';

import { UsageBar } from '@/components/usage-bar';
import { formatBytes, formatUptime } from '@/lib/format';
import type { Resources } from '@/types';

export function ServerResources({ resources }: { resources: Resources }) {
    const { cpu, memory, network } = resources;
    const usedMemory = memory.total - memory.available;
    const usedSwap = memory.swap_total - memory.swap_free;
    const root = resources.disks.find((disk) => disk.mount === '/') ?? resources.disks[0];
    const host = [resources.host.name, resources.host.os, resources.host.kernel && `Linux ${resources.host.kernel}`]
        .filter(Boolean)
        .join(' · ');

    return (
        <section aria-label="Server resources" className="grid gap-3">
            <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
                <Tile
                    label="CPU"
                    detail={`Load ${resources.load.map((value) => value.toFixed(2)).join(' · ')} on ${cpu.cores} cores`}
                    meter={<UsageBar used={cpu.usage} total={100} label="CPU used" />}
                >
                    {cpu.usage.toFixed(1)}%
                </Tile>
                <Tile
                    label="Memory"
                    detail={`${formatBytes(memory.available)} free of ${formatBytes(memory.total)}`}
                    meter={<UsageBar used={usedMemory} total={memory.total} label="Memory used" />}
                >
                    {formatBytes(usedMemory)}
                </Tile>
                {root && (
                    <Tile
                        label={`Disk ${root.mount}`}
                        detail={`${formatBytes(root.available)} free of ${formatBytes(root.size)}`}
                        meter={<UsageBar used={root.used} total={root.size} label="Disk used" />}
                    >
                        {formatBytes(root.used)}
                    </Tile>
                )}
                <Tile
                    label="Network"
                    detail={`${formatBytes(network.received)} in, ${formatBytes(network.sent)} out since start`}
                >
                    <span className="flex flex-wrap items-baseline gap-x-3">
                        <span className="inline-flex items-center gap-1">
                            <ArrowDownIcon aria-label="In" className="size-4 text-muted-foreground" />
                            {formatBytes(network.receive_rate)}/s
                        </span>
                        <span className="inline-flex items-center gap-1">
                            <ArrowUpIcon aria-label="Out" className="size-4 text-muted-foreground" />
                            {formatBytes(network.send_rate)}/s
                        </span>
                    </span>
                </Tile>
            </div>

            <div className="grid gap-3 lg:grid-cols-[2fr_3fr]">
                <dl className="grid grid-cols-2 content-start gap-x-4 gap-y-3 rounded-xl border bg-card px-4 py-3.5 text-sm shadow-xs">
                    <Fact label="Uptime">{formatUptime(resources.uptime)}</Fact>
                    <Fact label="Processes">
                        {resources.processes.running} running of {resources.processes.total}
                    </Fact>
                    <Fact label="Open connections">{resources.connections}</Fact>
                    <Fact label="Memory cache">{formatBytes(memory.cached)}</Fact>
                    <Fact label="Swap">
                        {memory.swap_total > 0
                            ? `${formatBytes(usedSwap)} of ${formatBytes(memory.swap_total)}`
                            : 'None'}
                    </Fact>
                    <Fact label="Disks">{resources.disks.length}</Fact>
                </dl>

                <div className="grid content-start gap-3 rounded-xl border bg-card px-4 py-3.5 shadow-xs">
                    <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
                        <p className="text-sm text-muted-foreground">CPU cores</p>
                        {cpu.model && <p className="truncate text-xs text-muted-foreground">{cpu.model}</p>}
                    </div>
                    <ul className="grid grid-cols-[repeat(auto-fill,minmax(4.5rem,1fr))] gap-x-3 gap-y-2">
                        {cpu.per_core.map((usage, core) => (
                            <li key={core} className="grid gap-1">
                                <div className="flex justify-between text-xs text-muted-foreground tabular-nums">
                                    <span>{core + 1}</span>
                                    <span>{Math.round(usage)}%</span>
                                </div>
                                <UsageBar used={usage} total={100} label={`Core ${core + 1} used`} />
                            </li>
                        ))}
                    </ul>
                </div>
            </div>

            {host && <p className="text-xs text-muted-foreground">{host}</p>}
        </section>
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
            <p className="text-xl font-semibold tracking-tight tabular-nums">{children}</p>
            {meter}
            <p className="text-xs text-muted-foreground">{detail}</p>
        </div>
    );
}

function Fact({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="grid gap-0.5">
            <dt className="text-xs text-muted-foreground">{label}</dt>
            <dd className="font-medium tabular-nums">{children}</dd>
        </div>
    );
}
