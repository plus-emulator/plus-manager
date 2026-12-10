import { router } from '@inertiajs/react';
import { CircleAlertIcon } from 'lucide-react';
import { useState } from 'react';

import { StatusDot } from '@/components/emulator-status';
import { PageHeader } from '@/components/page-header';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Switch } from '@/components/ui/switch';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { useCan } from '@/hooks/use-can';
import type { Plugin } from '@/types';

type Props = { plugins: Plugin[]; available: boolean };

const stateDots: Record<string, string> = {
    Active: 'bg-success',
    Starting: 'bg-warning',
    Restarting: 'bg-warning',
    Failed: 'bg-destructive',
    Rejected: 'bg-destructive',
    Stopped: 'bg-muted-foreground/50',
    Disabled: 'bg-muted-foreground/50',
};

export default function Index({ plugins, available }: Props) {
    const can = useCan();
    const [busy, setBusy] = useState<string | null>(null);
    const canToggle = can('plugins.toggle');

    function toggle(id: string, enabled: boolean) {
        router.put(
            `/plugins/${id}`,
            { enabled },
            {
                preserveScroll: true,
                onStart: () => setBusy(id),
                onFinish: () => setBusy(null),
            },
        );
    }

    return (
        <>
            <PageHeader
                title="Plugins"
                description="Plugins add features to the hotel. Switching one off also switches off its part in the game client."
            />
            {!available && (
                <Alert className="mb-6">
                    <CircleAlertIcon className="text-warning" />
                    <AlertTitle>The emulator does not answer</AlertTitle>
                    <AlertDescription>
                        The panel cannot read the plugin list. Check on the Emulator page that the emulator runs and
                        that its control port answers.
                    </AlertDescription>
                </Alert>
            )}
            {available && plugins.length === 0 ? (
                <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground">
                    There are no plugins in the plugins folder.
                </section>
            ) : (
                plugins.length > 0 && (
                    <div className="rounded-xl border bg-card">
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>Plugin</TableHead>
                                    <TableHead className="hidden sm:table-cell">Version</TableHead>
                                    <TableHead>State</TableHead>
                                    <TableHead className="hidden md:table-cell">Detail</TableHead>
                                    <TableHead className="text-right">On</TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {plugins.map((plugin) => (
                                    <TableRow key={plugin.id ?? plugin.name}>
                                        <TableCell>
                                            <div className="font-medium">{plugin.name}</div>
                                            {plugin.id && plugin.id !== plugin.name && (
                                                <div className="text-xs text-muted-foreground">{plugin.id}</div>
                                            )}
                                            {plugin.detail && (
                                                <div className="mt-0.5 text-xs whitespace-normal text-muted-foreground md:hidden">
                                                    {plugin.detail}
                                                </div>
                                            )}
                                        </TableCell>
                                        <TableCell className="hidden text-muted-foreground tabular-nums sm:table-cell">
                                            {plugin.version ?? '-'}
                                        </TableCell>
                                        <TableCell>
                                            <Badge variant="outline">
                                                <StatusDot
                                                    className={stateDots[plugin.state] ?? 'bg-muted-foreground/50'}
                                                />
                                                {plugin.state}
                                            </Badge>
                                        </TableCell>
                                        <TableCell className="hidden max-w-xs text-sm whitespace-normal text-muted-foreground md:table-cell">
                                            {plugin.detail || '-'}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {canToggle ? (
                                                <Switch
                                                    checked={plugin.enabled}
                                                    disabled={
                                                        !plugin.can_toggle ||
                                                        plugin.id === null ||
                                                        !available ||
                                                        busy !== null
                                                    }
                                                    onCheckedChange={(enabled) =>
                                                        plugin.id !== null && toggle(plugin.id, enabled)
                                                    }
                                                    aria-label={`Switch ${plugin.name} ${plugin.enabled ? 'off' : 'on'}`}
                                                />
                                            ) : (
                                                <span className="text-sm text-muted-foreground">
                                                    {plugin.enabled ? 'On' : 'Off'}
                                                </span>
                                            )}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    </div>
                )
            )}
        </>
    );
}
