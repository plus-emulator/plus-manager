import { Link, router, useForm, usePage } from '@inertiajs/react';
import { PencilIcon, PlusIcon, Trash2Icon } from 'lucide-react';
import { useState, type FormEvent, type ReactElement } from 'react';

import { ConfirmDialog } from '@/components/confirm-dialog';
import { FieldError } from '@/components/field-error';
import { PendingLabel } from '@/components/pending-label';
import { PageHeader } from '@/components/page-header';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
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
import type { Admin, RoleOption } from '@/types';

const demo = import.meta.env.MODE === 'demo';

type Props = { admins: Admin[]; roles: RoleOption[] };

export default function Index({ admins, roles }: Props) {
    const { auth } = usePage().props;
    const can = useCan();
    const manage = can('admins.manage');
    const viewerIsSuperAdmin = auth.user?.is_super_admin ?? false;

    return (
        <>
            <PageHeader
                title="Admins"
                description={
                    demo
                        ? 'Try assigning roles to sample admins. These accounts cannot log in.'
                        : 'People who can log in to this panel. Roles decide what each admin can do.'
                }
                actions={
                    manage && (
                        <AdminDialog
                            roles={roles}
                            viewerIsSuperAdmin={viewerIsSuperAdmin}
                            trigger={
                                <Button>
                                    <PlusIcon />
                                    Add admin
                                </Button>
                            }
                        />
                    )
                }
            />
            <div className="rounded-xl border bg-card shadow-xs">
                <Table>
                    <TableHeader>
                        <TableRow>
                            <TableHead>Admin</TableHead>
                            <TableHead>Roles</TableHead>
                            {manage && (
                                <TableHead className="text-right">
                                    <span className="sr-only">Actions</span>
                                </TableHead>
                            )}
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {admins.map((admin) => {
                            const isSelf = admin.id === auth.user?.id;

                            return (
                                <TableRow key={admin.id}>
                                    <TableCell>
                                        <div className="flex items-center gap-2 font-medium">
                                            {admin.name}
                                            {isSelf && <span className="text-xs text-muted-foreground">(you)</span>}
                                        </div>
                                        <div className="text-xs text-muted-foreground">{admin.username}</div>
                                    </TableCell>
                                    <TableCell className="whitespace-normal">
                                        <div className="flex flex-wrap gap-1">
                                            {admin.is_super_admin && <Badge>Super admin</Badge>}
                                            {admin.roles.map((role) => (
                                                <Badge key={role.id} variant="secondary">
                                                    {role.name}
                                                </Badge>
                                            ))}
                                            {!admin.is_super_admin && admin.roles.length === 0 && (
                                                <span className="text-sm text-muted-foreground">No roles</span>
                                            )}
                                        </div>
                                    </TableCell>
                                    {manage && (
                                        <TableCell className="text-right">
                                            {admin.editable && (
                                                <div className="-mr-2 flex justify-end gap-1">
                                                    <AdminDialog
                                                        admin={admin}
                                                        roles={roles}
                                                        viewerIsSuperAdmin={viewerIsSuperAdmin}
                                                        trigger={
                                                            <Button
                                                                variant="ghost"
                                                                size="icon"
                                                                aria-label={`Change ${admin.name}`}
                                                            >
                                                                <PencilIcon />
                                                            </Button>
                                                        }
                                                    />
                                                    {admin.deletable && (
                                                        <ConfirmDialog
                                                            trigger={
                                                                <Button
                                                                    variant="ghost"
                                                                    size="icon"
                                                                    aria-label={`Delete ${admin.name}`}
                                                                >
                                                                    <Trash2Icon />
                                                                </Button>
                                                            }
                                                            title={`Delete ${admin.name}?`}
                                                            description={
                                                                demo
                                                                    ? 'This removes the sample admin from this tab.'
                                                                    : 'This admin can no longer log in to the panel. The audit log keeps their past actions.'
                                                            }
                                                            confirmLabel="Delete admin"
                                                            onConfirm={() =>
                                                                router.delete(`/admins/${admin.id}`, {
                                                                    preserveScroll: true,
                                                                })
                                                            }
                                                        />
                                                    )}
                                                </div>
                                            )}
                                        </TableCell>
                                    )}
                                </TableRow>
                            );
                        })}
                    </TableBody>
                </Table>
            </div>
        </>
    );
}

type DialogProps = { admin?: Admin; roles: RoleOption[]; viewerIsSuperAdmin: boolean; trigger: ReactElement };

function AdminDialog({ admin, roles, viewerIsSuperAdmin, trigger }: DialogProps) {
    const [open, setOpen] = useState(false);

    return (
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogTrigger render={trigger} />
            <DialogContent className="sm:max-w-lg">
                <AdminForm
                    admin={admin}
                    roles={roles}
                    viewerIsSuperAdmin={viewerIsSuperAdmin}
                    onSaved={() => setOpen(false)}
                />
            </DialogContent>
        </Dialog>
    );
}

type FormProps = Omit<DialogProps, 'trigger'> & { onSaved: () => void };

function AdminForm({ admin, roles, viewerIsSuperAdmin, onSaved }: FormProps) {
    const viewer = usePage().props.auth.user;
    const isSelf = admin !== undefined && admin.id === viewer?.id;
    const loginEditable = admin?.login_editable ?? true;
    const form = useForm({
        name: admin?.name ?? '',
        username: admin?.username ?? '',
        password: '',
        password_confirmation: '',
        is_super_admin: admin?.is_super_admin ?? false,
        roles: admin?.roles.map((role) => role.id) ?? [],
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        const options = { preserveScroll: true, onSuccess: onSaved };

        if (admin) {
            form.put(`/admins/${admin.id}`, options);
        } else {
            form.post('/admins', options);
        }
    }

    function toggleRole(id: number, checked: boolean) {
        form.setData('roles', checked ? [...form.data.roles, id] : form.data.roles.filter((role) => role !== id));
    }

    return (
        <form onSubmit={submit} className="grid gap-5" noValidate>
            <DialogHeader>
                <DialogTitle>{admin ? `Change ${admin.name}` : 'Add admin'}</DialogTitle>
                <DialogDescription>
                    {demo
                        ? 'Use a made-up name and username. The demo does not create logins or use passwords.'
                        : admin
                          ? 'Change the details and roles of this admin.'
                          : 'The new admin logs in with this username and password.'}
                </DialogDescription>
            </DialogHeader>

            <div className="grid gap-x-4 gap-y-2 sm:grid-cols-2">
                <div className="grid content-start gap-1.5">
                    <Label htmlFor="admin-name">Name</Label>
                    <Input
                        id="admin-name"
                        value={form.data.name}
                        onChange={(event) => form.setData('name', event.target.value)}
                        aria-invalid={form.errors.name ? true : undefined}
                        autoComplete="off"
                    />
                    <FieldError message={form.errors.name} />
                </div>
                <div className="grid content-start gap-1.5">
                    <Label htmlFor="admin-username">Username</Label>
                    <Input
                        id="admin-username"
                        readOnly={!loginEditable}
                        value={form.data.username}
                        onChange={(event) => form.setData('username', event.target.value)}
                        aria-invalid={form.errors.username ? true : undefined}
                        autoComplete="off"
                    />
                    <FieldError message={form.errors.username} />
                </div>
                {!demo && loginEditable && !isSelf && (
                    <>
                        <div className="grid content-start gap-1.5">
                            <Label htmlFor="admin-password">Password</Label>
                            <Input
                                id="admin-password"
                                type="password"
                                value={form.data.password}
                                onChange={(event) => form.setData('password', event.target.value)}
                                aria-invalid={form.errors.password ? true : undefined}
                                autoComplete="new-password"
                            />
                            <FieldError message={form.errors.password} />
                        </div>
                        <div className="grid content-start gap-1.5">
                            <Label htmlFor="admin-password-confirmation">Repeat password</Label>
                            <Input
                                id="admin-password-confirmation"
                                type="password"
                                value={form.data.password_confirmation}
                                onChange={(event) => form.setData('password_confirmation', event.target.value)}
                                aria-invalid={form.errors.password_confirmation ? true : undefined}
                                autoComplete="new-password"
                            />
                            <FieldError message={form.errors.password_confirmation} />
                        </div>
                    </>
                )}
                {!demo && admin && (
                    <p className="text-sm text-muted-foreground sm:col-span-2">
                        {isSelf ? (
                            <>
                                Change your password on the{' '}
                                <Link href="/account" className="underline underline-offset-4">
                                    Account page
                                </Link>
                                .
                            </>
                        ) : loginEditable ? (
                            'Leave the password empty to keep the current password.'
                        ) : (
                            'To change the username or password, you need every permission this admin has.'
                        )}
                    </p>
                )}
            </div>

            <fieldset className="grid gap-3">
                <legend className="mb-3 text-sm font-medium">Access</legend>
                {viewerIsSuperAdmin && (
                    <Label className="items-start font-normal">
                        <Checkbox
                            checked={form.data.is_super_admin}
                            disabled={admin && !admin.super_admin_editable}
                            onCheckedChange={(checked) => form.setData('is_super_admin', checked === true)}
                        />
                        <span className="grid gap-1">
                            <span className="font-medium">Super admin</span>
                            <span className="text-muted-foreground">
                                {admin && !admin.super_admin_editable
                                    ? 'The last super admin must stay a super admin.'
                                    : 'Can do everything, whatever the roles say.'}
                            </span>
                        </span>
                    </Label>
                )}
                {form.errors.is_super_admin && <FieldError message={form.errors.is_super_admin} />}
                {roles.length === 0 ? (
                    <p className="text-sm text-muted-foreground">
                        There are no roles yet. Create one on the Roles page.
                    </p>
                ) : (
                    <div className="grid gap-2 rounded-lg border p-3 sm:grid-cols-2">
                        {roles.map((role) => (
                            <Label
                                key={role.id}
                                className="font-normal"
                                title={
                                    role.assignable ? undefined : 'You need every permission of this role to change it.'
                                }
                            >
                                <Checkbox
                                    checked={form.data.roles.includes(role.id)}
                                    disabled={!role.assignable}
                                    onCheckedChange={(checked) => toggleRole(role.id, checked === true)}
                                />
                                {role.name}
                            </Label>
                        ))}
                    </div>
                )}
                {form.errors.roles && <FieldError message={form.errors.roles} />}
            </fieldset>

            <DialogFooter>
                <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
                <Button type="submit" disabled={form.processing}>
                    <PendingLabel
                        pending={form.processing}
                        idle={admin ? 'Save changes' : 'Add admin'}
                        busy="Saving..."
                    />
                </Button>
            </DialogFooter>
        </form>
    );
}
