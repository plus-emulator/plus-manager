import { router } from '@inertiajs/react';
import { CircleAlertIcon, Trash2Icon } from 'lucide-react';
import { useRef, useState } from 'react';

import { ConfirmDialog } from '@/components/confirm-dialog';
import { StatusDot } from '@/components/emulator-status';
import { PackageUploadDialog } from '@/components/package-upload-dialog';
import { PageHeader } from '@/components/page-header';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Switch } from '@/components/ui/switch';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { useCan } from '@/hooks/use-can';
import { formatBytes } from '@/lib/format';
import type { ClientPlugin, Plugin } from '@/types';

type Props = {
    plugins: Plugin[];
    available: boolean;
    server_configured: boolean;
    unlisted_server_plugins: string[];
    client_configured: boolean;
    client_settings_error: string | null;
    client_plugins: ClientPlugin[];
    max_upload_mb: number;
};

const stateDots: Record<string, string> = {
    Active: 'bg-success',
    Starting: 'bg-warning',
    Restarting: 'bg-warning',
    Failed: 'bg-destructive',
    Rejected: 'bg-destructive',
    Stopped: 'bg-muted-foreground/50',
    Disabled: 'bg-muted-foreground/50',
};

export default function Index({
    plugins,
    available,
    server_configured,
    unlisted_server_plugins,
    client_configured,
    client_settings_error,
    client_plugins,
    max_upload_mb,
}: Props) {
    const can = useCan();
    const canToggle = can('plugins.toggle');
    const canInstall = can('plugins.install');
    const [chosen, setChosen] = useState<Record<string, boolean>>({});
    const queued = useRef(new Map<string, boolean>());
    const sent = useRef(new Map<string, boolean>());
    const sending = useRef(false);

    function sendNext() {
        if (sending.current) {
            return;
        }

        for (const [id, enabled] of queued.current) {
            queued.current.delete(id);

            if (sent.current.get(id) === enabled) {
                continue;
            }

            sending.current = true;
            sent.current.set(id, enabled);
            router.put(
                `/plugins/${id}`,
                { enabled },
                {
                    preserveScroll: true,
                    preserveState: true,
                    onFinish: () => {
                        sending.current = false;
                        sendNext();
                    },
                },
            );

            return;
        }

        sent.current.clear();
        setChosen({});
    }

    function toggle(id: string, enabled: boolean) {
        setChosen((current) => ({ ...current, [id]: enabled }));
        queued.current.set(id, enabled);
        sendNext();
    }

    return (
        <>
            <PageHeader
                title="Plugins"
                description="Plugins add features to the hotel. Server plugins run in the emulator, client plugins run in the game client of every player."
            />
            <div className="grid gap-8">
                <section className="grid gap-3">
                    <div className="flex flex-wrap items-end justify-between gap-4">
                        <div className="grid gap-1">
                            <h2 className="font-semibold tracking-tight">Server plugins</h2>
                            <p className="max-w-prose text-sm text-muted-foreground">
                                Switching one off also switches off its part in the game client.
                            </p>
                        </div>
                        {import.meta.env.MODE !== 'demo' && server_configured && canInstall && (
                            <PackageUploadDialog
                                url="/plugins"
                                title="Upload a server plugin"
                                description="A .dll named after the plugin, or a .zip with that .dll at the top. The .zip name begins with the plugin name."
                                warning="A server plugin runs code on the server with the rights of the emulator. Upload only plugins you trust."
                                accept=".zip,.dll"
                                maxMb={max_upload_mb}
                            />
                        )}
                    </div>
                    {!available && (
                        <Alert>
                            <CircleAlertIcon className="text-warning" />
                            <AlertTitle>The emulator does not answer</AlertTitle>
                            <AlertDescription>
                                The panel cannot read the plugin list. Check on the Emulator page that the emulator runs
                                and that its control port answers.
                            </AlertDescription>
                        </Alert>
                    )}
                    {available && plugins.length === 0 ? (
                        <p className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                            There are no plugins in the plugins folder.
                        </p>
                    ) : (
                        plugins.length > 0 && (
                            <div className="rounded-xl border bg-card shadow-xs">
                                <Table>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>Plugin</TableHead>
                                            <TableHead className="hidden sm:table-cell">Version</TableHead>
                                            <TableHead className="w-32">State</TableHead>
                                            <TableHead className="hidden md:table-cell">Detail</TableHead>
                                            <TableHead className="text-right">On</TableHead>
                                            {canInstall && (
                                                <TableHead className="w-12 text-right">
                                                    <span className="sr-only">Actions</span>
                                                </TableHead>
                                            )}
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {plugins.map((plugin) => {
                                            const on =
                                                (plugin.id !== null ? chosen[plugin.id] : undefined) ?? plugin.enabled;

                                            return (
                                                <TableRow key={plugin.id ?? plugin.name}>
                                                    <TableCell>
                                                        <div className="font-medium">{plugin.name}</div>
                                                        {plugin.id && plugin.id !== plugin.name && (
                                                            <div className="text-xs text-muted-foreground">
                                                                {plugin.id}
                                                            </div>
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
                                                                className={
                                                                    stateDots[plugin.state] ?? 'bg-muted-foreground/50'
                                                                }
                                                            />
                                                            {plugin.state}
                                                        </Badge>
                                                    </TableCell>
                                                    <TableCell className="hidden max-w-xs text-sm whitespace-normal text-muted-foreground md:table-cell">
                                                        {plugin.detail || '-'}
                                                    </TableCell>
                                                    <TableCell>
                                                        <div className="flex justify-end">
                                                            {canToggle ? (
                                                                <Switch
                                                                    checked={on}
                                                                    disabled={
                                                                        !plugin.can_toggle ||
                                                                        plugin.id === null ||
                                                                        !available
                                                                    }
                                                                    onCheckedChange={(enabled) =>
                                                                        plugin.id !== null && toggle(plugin.id, enabled)
                                                                    }
                                                                    aria-label={`Switch ${plugin.name} ${on ? 'off' : 'on'}`}
                                                                />
                                                            ) : (
                                                                <span className="text-sm text-muted-foreground">
                                                                    {on ? 'On' : 'Off'}
                                                                </span>
                                                            )}
                                                        </div>
                                                    </TableCell>
                                                    {canInstall && (
                                                        <TableCell className="text-right">
                                                            {plugin.installed && plugin.id !== null && (
                                                                <DeleteServerPlugin id={plugin.id} name={plugin.name} />
                                                            )}
                                                        </TableCell>
                                                    )}
                                                </TableRow>
                                            );
                                        })}
                                    </TableBody>
                                </Table>
                            </div>
                        )
                    )}
                    {unlisted_server_plugins.length > 0 && (
                        <UnlistedServerPlugins ids={unlisted_server_plugins} canInstall={canInstall} />
                    )}
                </section>

                <ClientPlugins
                    configured={client_configured}
                    settingsError={client_settings_error}
                    plugins={client_plugins}
                    canToggle={canToggle}
                    canInstall={canInstall}
                    maxMb={max_upload_mb}
                />
            </div>
        </>
    );
}

function DeleteServerPlugin({ id, name }: { id: string; name: string }) {
    return (
        <ConfirmDialog
            trigger={
                <Button variant="ghost" size="icon" className="-mr-2" aria-label={`Delete ${name}`}>
                    <Trash2Icon />
                </Button>
            }
            title={`Delete the plugin ${name}?`}
            description="The emulator stops the plugin and its files move to the backups of the panel. The data the plugin saved stays."
            confirmLabel="Delete plugin"
            onConfirm={() => router.delete(`/plugins/${id}`, { preserveScroll: true })}
        />
    );
}

function UnlistedServerPlugins({ ids, canInstall }: { ids: string[]; canInstall: boolean }) {
    return (
        <div className="grid gap-2 pt-2">
            <h3 className="text-sm font-medium">Plugin files without a running plugin</h3>
            <ul className="divide-y rounded-xl border bg-card shadow-xs">
                {ids.map((id) => (
                    <li key={id} className="flex items-center justify-between gap-4 px-4 py-3">
                        <div className="grid gap-0.5">
                            <span className="font-mono text-sm">{id}</span>
                            <span className="text-xs text-muted-foreground">
                                The emulator lists no plugin with this id. It may be rejected, or the id inside the DLL
                                may differ from the file name.
                            </span>
                        </div>
                        {canInstall && <DeleteServerPlugin id={id} name={id} />}
                    </li>
                ))}
            </ul>
        </div>
    );
}

type ClientPluginsProps = {
    configured: boolean;
    settingsError: string | null;
    plugins: ClientPlugin[];
    canToggle: boolean;
    canInstall: boolean;
    maxMb: number;
};

function ClientPlugins({ configured, settingsError, plugins, canToggle, canInstall, maxMb }: ClientPluginsProps) {
    const [busy, setBusy] = useState<string | null>(null);

    function toggle(id: string, enabled: boolean) {
        setBusy(id);
        router.put(
            `/client-plugins/${id}`,
            { enabled },
            { preserveScroll: true, preserveState: true, onFinish: () => setBusy(null) },
        );
    }

    return (
        <section className="grid gap-3">
            <div className="flex flex-wrap items-end justify-between gap-4">
                <div className="grid gap-1">
                    <h2 className="font-semibold tracking-tight">Client plugins</h2>
                    <p className="max-w-prose text-sm text-muted-foreground">
                        Client plugins run in the game client. Players get a change when they load the hotel again.
                    </p>
                </div>
                {import.meta.env.MODE !== 'demo' && configured && canInstall && (
                    <PackageUploadDialog
                        url="/client-plugins"
                        title="Upload a client plugin"
                        description="A .zip with plugin.json at the top. A new plugin stays off until you switch it on."
                        warning="A client plugin runs code in the browser of every player. Upload only plugins you trust."
                        accept=".zip"
                        maxMb={maxMb}
                    />
                )}
            </div>
            {!configured ? (
                <p className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                    No client folder is set. Set <code className="font-mono">CLIENT_PATH</code> in the panel settings to
                    the Volt folder that holds <code className="font-mono">plugins/</code>.
                </p>
            ) : (
                <>
                    {settingsError && (
                        <Alert variant="destructive">
                            <AlertTitle>The client settings file could not be read</AlertTitle>
                            <AlertDescription>{settingsError}</AlertDescription>
                        </Alert>
                    )}
                    {plugins.length === 0 ? (
                        <p className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                            There are no client plugins yet.
                        </p>
                    ) : (
                        <div className="rounded-xl border bg-card shadow-xs">
                            <Table>
                                <TableHeader>
                                    <TableRow>
                                        <TableHead>Plugin</TableHead>
                                        <TableHead className="hidden sm:table-cell">Version</TableHead>
                                        <TableHead className="hidden md:table-cell">Authors</TableHead>
                                        <TableHead className="hidden text-right sm:table-cell">Size</TableHead>
                                        <TableHead className="text-right">On</TableHead>
                                        {canInstall && (
                                            <TableHead className="w-12 text-right">
                                                <span className="sr-only">Actions</span>
                                            </TableHead>
                                        )}
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {plugins.map((plugin) => (
                                        <TableRow key={plugin.id}>
                                            <TableCell className="whitespace-normal">
                                                <div className="font-medium">{plugin.name}</div>
                                                <div className="font-mono text-xs text-muted-foreground">
                                                    {plugin.id}
                                                </div>
                                                {plugin.problem && (
                                                    <div className="mt-0.5 text-xs text-destructive">
                                                        {plugin.problem}
                                                    </div>
                                                )}
                                            </TableCell>
                                            <TableCell className="hidden text-muted-foreground tabular-nums sm:table-cell">
                                                {plugin.version ?? '-'}
                                            </TableCell>
                                            <TableCell className="hidden max-w-xs text-sm whitespace-normal text-muted-foreground md:table-cell">
                                                {plugin.authors.join(', ') || '-'}
                                            </TableCell>
                                            <TableCell className="hidden text-right text-muted-foreground tabular-nums sm:table-cell">
                                                {formatBytes(plugin.size)}
                                            </TableCell>
                                            <TableCell>
                                                <div className="flex justify-end">
                                                    {canToggle ? (
                                                        <Switch
                                                            checked={plugin.enabled}
                                                            disabled={
                                                                busy !== null ||
                                                                settingsError !== null ||
                                                                (plugin.problem !== null && !plugin.enabled)
                                                            }
                                                            onCheckedChange={(enabled) => toggle(plugin.id, enabled)}
                                                            aria-label={`Switch ${plugin.name} ${plugin.enabled ? 'off' : 'on'}`}
                                                        />
                                                    ) : (
                                                        <span className="text-sm text-muted-foreground">
                                                            {plugin.enabled ? 'On' : 'Off'}
                                                        </span>
                                                    )}
                                                </div>
                                            </TableCell>
                                            {canInstall && (
                                                <TableCell className="text-right">
                                                    <ConfirmDialog
                                                        trigger={
                                                            <Button
                                                                variant="ghost"
                                                                size="icon"
                                                                className="-mr-2"
                                                                aria-label={`Delete ${plugin.name}`}
                                                            >
                                                                <Trash2Icon />
                                                            </Button>
                                                        }
                                                        title={`Delete the client plugin ${plugin.name}?`}
                                                        description="Players no longer get the plugin when they load the hotel. The panel keeps a copy in its backups."
                                                        confirmLabel="Delete plugin"
                                                        onConfirm={() =>
                                                            router.delete(`/client-plugins/${plugin.id}`, {
                                                                preserveScroll: true,
                                                            })
                                                        }
                                                    />
                                                </TableCell>
                                            )}
                                        </TableRow>
                                    ))}
                                </TableBody>
                            </Table>
                        </div>
                    )}
                </>
            )}
        </section>
    );
}
