import { Link, router, useForm } from '@inertiajs/react';
import { FileCogIcon, PlusIcon, Trash2Icon } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { ConfirmDialog } from '@/components/confirm-dialog';
import { FieldError } from '@/components/field-error';
import { PageHeader } from '@/components/page-header';
import { PendingLabel } from '@/components/pending-label';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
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
import type { Site } from '@/types';

type Props = { configured: boolean; editable: boolean; sites: Site[]; read_error: string | null };

const kinds: Record<NonNullable<Site['kind']>, string> = {
    proxy: 'Sends to',
    redirect: 'Redirects to',
    status: 'Answers with status',
    files: 'Serves files from',
};

export default function Index({ configured, editable, sites, read_error }: Props) {
    const can = useCan();
    const server = editable ? 'nginx' : 'IIS';

    return (
        <>
            <PageHeader
                title="Web server"
                description={
                    editable
                        ? 'The sites nginx serves. Every change is tested first. When the test fails, the old config stays.'
                        : 'The IIS sites Plus Manager added. Every new site is checked first. When the check fails, the site is removed again.'
                }
                actions={
                    configured && (
                        <>
                            {editable && (
                                <Button
                                    variant="outline"
                                    nativeButton={false}
                                    render={<Link href="/web-server/config" />}
                                >
                                    <FileCogIcon />
                                    {can('webserver.manage') ? 'Edit config' : 'View config'}
                                </Button>
                            )}
                            {can('webserver.manage') && <AddSiteDialog server={server} />}
                        </>
                    )
                }
            />
            {!configured ? (
                <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                    No web server config is set. Set <code className="font-mono">NGINX_CONFIG</code> in the panel
                    settings to the nginx file that holds your sites. On Windows, set{' '}
                    <code className="font-mono">SYSTEM_HELPER_PIPE</code> to use IIS through the system helper.
                </section>
            ) : read_error ? (
                <Alert variant="destructive">
                    <AlertTitle>The config could not be read</AlertTitle>
                    <AlertDescription>{read_error}</AlertDescription>
                </Alert>
            ) : sites.length === 0 ? (
                <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                    {editable ? 'The config has no sites yet.' : 'Plus Manager has not added an IIS site yet.'}
                </section>
            ) : (
                <div className="rounded-xl border bg-card shadow-xs">
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Domain</TableHead>
                                <TableHead>Listens on</TableHead>
                                <TableHead>What it does</TableHead>
                                <TableHead className="text-right">
                                    <span className="sr-only">Actions</span>
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {sites.map((site) => {
                                const [name, ...aliases] = site.names;

                                return (
                                    <TableRow key={`${site.index}-${name}`}>
                                        <TableCell className="whitespace-normal">
                                            <div className="font-medium">{name ?? 'No name'}</div>
                                            {aliases.length > 0 && (
                                                <div className="text-xs text-muted-foreground">
                                                    Also {aliases.join(', ')}
                                                </div>
                                            )}
                                        </TableCell>
                                        <TableCell className="font-mono text-xs text-muted-foreground">
                                            {site.listen.join(', ') || '-'}
                                        </TableCell>
                                        <TableCell className="whitespace-normal">
                                            {site.kind ? (
                                                <>
                                                    <span className="text-muted-foreground">{kinds[site.kind]} </span>
                                                    <span className="font-mono text-xs break-all">{site.target}</span>
                                                </>
                                            ) : (
                                                <span className="text-muted-foreground">-</span>
                                            )}
                                        </TableCell>
                                        <TableCell className="text-right">
                                            {can('webserver.manage') && name && (
                                                <ConfirmDialog
                                                    trigger={
                                                        <Button
                                                            variant="ghost"
                                                            size="icon"
                                                            className="-mr-2"
                                                            aria-label={`Delete ${name}`}
                                                        >
                                                            <Trash2Icon />
                                                        </Button>
                                                    }
                                                    title={`Delete the site ${name}?`}
                                                    description={
                                                        editable
                                                            ? 'nginx stops serving this domain. The panel keeps a backup of the config, so you can restore it on the config page.'
                                                            : 'IIS stops serving this domain. The panel saves an IIS config backup on the server first.'
                                                    }
                                                    confirmLabel="Delete site"
                                                    onConfirm={() =>
                                                        router.delete(`/web-server/sites/${site.index}`, {
                                                            data: { name },
                                                            preserveScroll: true,
                                                        })
                                                    }
                                                />
                                            )}
                                        </TableCell>
                                    </TableRow>
                                );
                            })}
                        </TableBody>
                    </Table>
                </div>
            )}
        </>
    );
}

function AddSiteDialog({ server }: { server: string }) {
    const [open, setOpen] = useState(false);
    const form = useForm({ domain: '', port: '' });

    function submit(event: FormEvent) {
        event.preventDefault();
        form.post('/web-server/sites', {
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
                        Add site
                    </Button>
                }
            />
            <DialogContent className="sm:max-w-md">
                <form onSubmit={submit} className="grid gap-5" noValidate>
                    <DialogHeader>
                        <DialogTitle>Add site</DialogTitle>
                        <DialogDescription>
                            {server} sends the domain to a program on this server. The domain also needs a DNS record
                            that points to this server.
                        </DialogDescription>
                    </DialogHeader>
                    <div className="grid content-start gap-1.5">
                        <Label htmlFor="site-domain">Domain</Label>
                        <Input
                            id="site-domain"
                            value={form.data.domain}
                            onChange={(event) => form.setData('domain', event.target.value)}
                            placeholder="shop.example.com"
                            aria-invalid={form.errors.domain ? true : undefined}
                            autoComplete="off"
                            spellCheck={false}
                        />
                        <FieldError message={form.errors.domain} />
                    </div>
                    <div className="grid content-start gap-1.5">
                        <Label htmlFor="site-port">Port of the program</Label>
                        <Input
                            id="site-port"
                            value={form.data.port}
                            onChange={(event) => form.setData('port', event.target.value)}
                            placeholder="3000"
                            inputMode="numeric"
                            aria-invalid={form.errors.port ? true : undefined}
                            autoComplete="off"
                        />
                        <FieldError message={form.errors.port} />
                    </div>
                    <DialogFooter>
                        <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
                        <Button type="submit" disabled={form.processing}>
                            <PendingLabel pending={form.processing} idle="Add site" busy="Testing" />
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}
