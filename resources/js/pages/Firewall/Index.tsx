import { router, useForm } from '@inertiajs/react';
import { LockIcon, PlusIcon, Trash2Icon } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { ConfirmDialog } from '@/components/confirm-dialog';
import { FieldError } from '@/components/field-error';
import { NativeSelect } from '@/components/native-select';
import { PageHeader } from '@/components/page-header';
import { PendingLabel } from '@/components/pending-label';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { useCan } from '@/hooks/use-can';
import { cn } from '@/lib/utils';
import type { FirewallRule, FirewallStatus, ListeningPort } from '@/types';

type Props = {
    configured: boolean;
    firewall_status: FirewallStatus | null;
    rules: FirewallRule[];
    ports: ListeningPort[];
    protected_ports: number[];
    read_error: string | null;
    windows: boolean;
};

const actionLabels: Record<string, string> = { allow: 'Allow', deny: 'Block', reject: 'Reject', limit: 'Limit' };

export default function Index({
    configured,
    firewall_status: status,
    rules,
    ports,
    protected_ports,
    read_error,
    windows,
}: Props) {
    const can = useCan();
    const manage = configured && status !== null && can('firewall.manage');
    const blocked = ports.filter((port) => !port.allowed && !protected_ports.includes(port.port));
    const kept = protected_ports.join(', ');

    return (
        <>
            <PageHeader
                title="Firewall"
                description="Choose which ports the internet can reach. Ports that no rule allows are blocked while the firewall is on."
                actions={manage && <AddRuleDialog windows={windows} />}
            />
            <div className="grid gap-8">
                {!configured ? (
                    <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                        No firewall command is set. Set <code className="font-mono">FIREWALL_COMMAND</code> in the panel
                        settings, for example to <code className="font-mono">sudo -n ufw</code>. On Windows, set{' '}
                        <code className="font-mono">SYSTEM_HELPER_PIPE</code> to use Windows Firewall through the system
                        helper.
                    </section>
                ) : read_error || status === null ? (
                    <Alert variant="destructive">
                        <AlertTitle>The firewall could not be read</AlertTitle>
                        <AlertDescription>{read_error}</AlertDescription>
                    </Alert>
                ) : (
                    <section
                        aria-label="Firewall status"
                        className="flex flex-wrap items-start justify-between gap-4 rounded-xl border bg-card px-6 py-5 shadow-xs"
                    >
                        <div className="grid gap-1">
                            <p className="flex items-center gap-2.5 text-2xl font-semibold tracking-tight">
                                <span
                                    aria-hidden
                                    className={cn(
                                        'inline-block size-2.5 rounded-full',
                                        status.active ? 'bg-success' : 'bg-warning',
                                    )}
                                />
                                {status.active ? 'On' : 'Off'}
                            </p>
                            <p className="max-w-prose text-sm text-muted-foreground">
                                {status.active
                                    ? `New connections are ${status.incoming === 'deny' ? 'blocked' : (status.incoming ?? 'handled')} unless a rule allows them.`
                                    : 'Every open port below is reachable from the internet.'}
                            </p>
                        </div>
                        {manage && windows && status.active && (
                            <p className="max-w-xs text-sm text-muted-foreground">
                                Plus Manager keeps Windows Firewall on and changes only the rules in its own group.
                            </p>
                        )}
                        {manage &&
                            !(windows && status.active) &&
                            (status.active ? (
                                <ConfirmDialog
                                    trigger={<Button variant="outline">Switch off</Button>}
                                    title="Switch the firewall off?"
                                    description="Every open port on this server becomes reachable from the internet."
                                    confirmLabel="Switch off"
                                    onConfirm={() => router.post('/firewall/disable', {}, { preserveScroll: true })}
                                />
                            ) : (
                                <ConfirmDialog
                                    trigger={<Button>Switch on</Button>}
                                    title="Switch the firewall on?"
                                    description={
                                        blocked.length > 0
                                            ? `Port ${kept} stays open. These open ports have no allow rule and will be blocked: ${blocked.map((port) => `${port.port}/${port.protocol}`).join(', ')}. Add rules for the ones the hotel needs first.`
                                            : `Port ${kept} stays open. Every other open port has an allow rule.`
                                    }
                                    confirmLabel="Switch on"
                                    onConfirm={() => router.post('/firewall/enable', {}, { preserveScroll: true })}
                                />
                            ))}
                    </section>
                )}

                {configured && status !== null && (
                    <section className="grid gap-3">
                        <h2 className="font-semibold tracking-tight">Rules</h2>
                        {rules.length === 0 ? (
                            <p className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                                There are no rules yet.
                            </p>
                        ) : (
                            <div className="rounded-xl border bg-card shadow-xs">
                                <Table>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>Action</TableHead>
                                            <TableHead>Port</TableHead>
                                            <TableHead>From</TableHead>
                                            <TableHead>Note</TableHead>
                                            <TableHead className="text-right">
                                                <span className="sr-only">Actions</span>
                                            </TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {rules.map((rule) => (
                                            <TableRow key={rule.spec}>
                                                <TableCell>
                                                    <Badge
                                                        variant={
                                                            rule.action === 'allow' || rule.action === 'limit'
                                                                ? 'secondary'
                                                                : 'destructive'
                                                        }
                                                    >
                                                        {actionLabels[rule.action] ?? rule.action}
                                                    </Badge>
                                                </TableCell>
                                                <TableCell className="tabular-nums">
                                                    {rule.port ?? 'All ports'}
                                                    {rule.protocol !== 'any' && (
                                                        <span className="text-muted-foreground">/{rule.protocol}</span>
                                                    )}
                                                </TableCell>
                                                <TableCell className="font-mono text-xs">{rule.from}</TableCell>
                                                <TableCell className="text-muted-foreground">
                                                    {rule.comment ?? '-'}
                                                </TableCell>
                                                <TableCell className="text-right">
                                                    {rule.protected ? (
                                                        <span
                                                            className="inline-flex items-center gap-1 text-xs text-muted-foreground"
                                                            title="This rule keeps a protected port open, so nobody is locked out."
                                                        >
                                                            <LockIcon className="size-3.5" />
                                                            Kept
                                                        </span>
                                                    ) : (
                                                        manage && (
                                                            <ConfirmDialog
                                                                trigger={
                                                                    <Button
                                                                        variant="ghost"
                                                                        size="icon"
                                                                        className="-mr-2"
                                                                        aria-label={`Delete the rule ${rule.spec}`}
                                                                    >
                                                                        <Trash2Icon />
                                                                    </Button>
                                                                }
                                                                title="Delete this rule?"
                                                                description={
                                                                    windows
                                                                        ? `Windows Firewall rule ${rule.spec}`
                                                                        : `ufw ${rule.spec}`
                                                                }
                                                                confirmLabel="Delete rule"
                                                                onConfirm={() =>
                                                                    router.delete('/firewall/rules', {
                                                                        data: { spec: rule.spec },
                                                                        preserveScroll: true,
                                                                    })
                                                                }
                                                            />
                                                        )
                                                    )}
                                                </TableCell>
                                            </TableRow>
                                        ))}
                                    </TableBody>
                                </Table>
                            </div>
                        )}
                    </section>
                )}

                <section className="grid gap-3">
                    <div className="grid gap-1">
                        <h2 className="font-semibold tracking-tight">Open ports</h2>
                        <p className="max-w-prose text-sm text-muted-foreground">
                            Programs on this server that wait for connections from outside. Ports that only this server
                            can reach are not listed.
                        </p>
                    </div>
                    <div className="rounded-xl border bg-card shadow-xs">
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>Port</TableHead>
                                    <TableHead>Address</TableHead>
                                    <TableHead>Rule</TableHead>
                                    <TableHead className="text-right">
                                        <span className="sr-only">Actions</span>
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {ports.map((port) => (
                                    <TableRow key={`${port.port}/${port.protocol}`}>
                                        <TableCell className="tabular-nums">
                                            {port.port}
                                            <span className="text-muted-foreground">/{port.protocol}</span>
                                        </TableCell>
                                        <TableCell className="font-mono text-xs">{port.address}</TableCell>
                                        <TableCell>
                                            {port.allowed ? (
                                                'Allowed'
                                            ) : (
                                                <span className="text-muted-foreground">No allow rule</span>
                                            )}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {manage && !port.allowed && (
                                                <Button
                                                    variant="ghost"
                                                    size="sm"
                                                    className="-mr-2"
                                                    onClick={() =>
                                                        router.post(
                                                            '/firewall/rules',
                                                            {
                                                                action: 'allow',
                                                                port: String(port.port),
                                                                protocol: port.protocol,
                                                                from: '',
                                                                comment: '',
                                                            },
                                                            { preserveScroll: true },
                                                        )
                                                    }
                                                >
                                                    Allow
                                                </Button>
                                            )}
                                        </TableCell>
                                    </TableRow>
                                ))}
                            </TableBody>
                        </Table>
                    </div>
                </section>
            </div>
        </>
    );
}

function AddRuleDialog({ windows }: { windows: boolean }) {
    const [open, setOpen] = useState(false);
    const form = useForm({ action: 'allow', port: '', protocol: 'tcp', from: '', comment: '' });

    function submit(event: FormEvent) {
        event.preventDefault();
        form.post('/firewall/rules', {
            preserveScroll: true,
            onSuccess: () => {
                setOpen(false);
                form.reset();
            },
        });
    }

    return (
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogTrigger
                render={
                    <Button>
                        <PlusIcon />
                        Add rule
                    </Button>
                }
            />
            <DialogContent className="sm:max-w-md">
                <form onSubmit={submit} className="grid gap-4" noValidate>
                    <DialogHeader>
                        <DialogTitle>Add firewall rule</DialogTitle>
                        <DialogDescription>
                            Allow or block a port. Leave the address empty for everyone.
                            {!windows && ' Limit allows a port but blocks an address that connects too often.'}
                        </DialogDescription>
                    </DialogHeader>
                    <div className="grid grid-cols-2 gap-3">
                        <div className="grid content-start gap-1.5">
                            <Label htmlFor="rule-action">Action</Label>
                            <NativeSelect
                                id="rule-action"
                                value={form.data.action}
                                onChange={(event) => form.setData('action', event.target.value)}
                                aria-invalid={form.errors.action ? true : undefined}
                            >
                                <option value="allow">Allow</option>
                                {!windows && <option value="limit">Limit</option>}
                                <option value="deny">Block</option>
                                {!windows && <option value="reject">Reject</option>}
                            </NativeSelect>
                            <FieldError message={form.errors.action} />
                        </div>
                        <div className="grid content-start gap-1.5">
                            <Label htmlFor="rule-protocol">Protocol</Label>
                            <NativeSelect
                                id="rule-protocol"
                                value={form.data.protocol}
                                onChange={(event) => form.setData('protocol', event.target.value)}
                                aria-invalid={form.errors.protocol ? true : undefined}
                            >
                                <option value="tcp">TCP</option>
                                <option value="udp">UDP</option>
                                <option value="any">TCP and UDP</option>
                            </NativeSelect>
                            <FieldError message={form.errors.protocol} />
                        </div>
                    </div>
                    <div className="grid content-start gap-1.5">
                        <Label htmlFor="rule-port">Port</Label>
                        <Input
                            id="rule-port"
                            value={form.data.port}
                            onChange={(event) => form.setData('port', event.target.value)}
                            placeholder="30002, 6000:6007 or 80,443"
                            aria-invalid={form.errors.port ? true : undefined}
                            autoComplete="off"
                        />
                        <FieldError message={form.errors.port} />
                    </div>
                    <div className="grid content-start gap-1.5">
                        <Label htmlFor="rule-from">From address</Label>
                        <Input
                            id="rule-from"
                            value={form.data.from}
                            onChange={(event) => form.setData('from', event.target.value)}
                            placeholder="Everyone"
                            aria-invalid={form.errors.from ? true : undefined}
                            autoComplete="off"
                            spellCheck={false}
                        />
                        <FieldError message={form.errors.from} />
                    </div>
                    <div className="grid content-start gap-1.5">
                        <Label htmlFor="rule-comment">Note</Label>
                        <Input
                            id="rule-comment"
                            value={form.data.comment}
                            onChange={(event) => form.setData('comment', event.target.value)}
                            placeholder="Hotel websocket"
                            aria-invalid={form.errors.comment ? true : undefined}
                            autoComplete="off"
                        />
                        <FieldError message={form.errors.comment} />
                    </div>
                    <DialogFooter>
                        <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
                        <Button type="submit" disabled={form.processing}>
                            <PendingLabel pending={form.processing} idle="Add rule" busy="Adding" />
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}
