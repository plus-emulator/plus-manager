import { router, useForm } from '@inertiajs/react';
import { PencilIcon, PlusIcon, Trash2Icon } from 'lucide-react';
import { useState, type FormEvent, type ReactElement } from 'react';

import { ConfirmDialog } from '@/components/confirm-dialog';
import { FieldError } from '@/components/field-error';
import { PendingLabel } from '@/components/pending-label';
import { PageHeader } from '@/components/page-header';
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
import type { PermissionOption, Role } from '@/types';

type Props = { roles: Role[]; permissions: PermissionOption[] };

function permissionCount(count: number) {
    return count === 1 ? '1 permission' : `${count} permissions`;
}

export default function Index({ roles, permissions }: Props) {
    const labels = new Map(permissions.map((permission) => [permission.key, permission.label]));

    return (
        <>
            <PageHeader
                title="Roles"
                description="A role is a set of permissions. Give roles to admins on the Admins page."
                actions={
                    <RoleDialog
                        permissions={permissions}
                        trigger={
                            <Button>
                                <PlusIcon />
                                Add role
                            </Button>
                        }
                    />
                }
            />
            {roles.length === 0 ? (
                <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                    There are no roles yet. Add a role to give admins access to parts of the panel.
                </section>
            ) : (
                <div className="rounded-xl border bg-card shadow-xs">
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Role</TableHead>
                                <TableHead>Permissions</TableHead>
                                <TableHead className="text-right">
                                    <span className="sr-only">Actions</span>
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {roles.map((role) => (
                                <TableRow key={role.id}>
                                    <TableCell className="font-medium">{role.name}</TableCell>
                                    <TableCell className="whitespace-normal">
                                        <div className="tabular-nums">{permissionCount(role.permissions.length)}</div>
                                        <div className="line-clamp-1 text-xs text-muted-foreground">
                                            {role.permissions.map((key) => labels.get(key) ?? key).join(', ')}
                                        </div>
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {role.editable && (
                                            <div className="-mr-2 flex justify-end gap-1">
                                                <RoleDialog
                                                    role={role}
                                                    permissions={permissions}
                                                    trigger={
                                                        <Button
                                                            variant="ghost"
                                                            size="icon"
                                                            aria-label={`Change ${role.name}`}
                                                        >
                                                            <PencilIcon />
                                                        </Button>
                                                    }
                                                />
                                                <ConfirmDialog
                                                    trigger={
                                                        <Button
                                                            variant="ghost"
                                                            size="icon"
                                                            aria-label={`Delete ${role.name}`}
                                                        >
                                                            <Trash2Icon />
                                                        </Button>
                                                    }
                                                    title={`Delete the role ${role.name}?`}
                                                    description="Admins with this role lose the permissions it gives them."
                                                    confirmLabel="Delete role"
                                                    onConfirm={() =>
                                                        router.delete(`/roles/${role.id}`, { preserveScroll: true })
                                                    }
                                                />
                                            </div>
                                        )}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                </div>
            )}
        </>
    );
}

type DialogProps = { role?: Role; permissions: PermissionOption[]; trigger: ReactElement };

function RoleDialog({ role, permissions, trigger }: DialogProps) {
    const [open, setOpen] = useState(false);

    return (
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogTrigger render={trigger} />
            <DialogContent className="sm:max-w-lg">
                <RoleForm role={role} permissions={permissions} onSaved={() => setOpen(false)} />
            </DialogContent>
        </Dialog>
    );
}

function groupPermissions(permissions: PermissionOption[]) {
    const groups = new Map<string, PermissionOption[]>();

    for (const permission of permissions) {
        groups.set(permission.group, [...(groups.get(permission.group) ?? []), permission]);
    }

    return [...groups];
}

type FormProps = Omit<DialogProps, 'trigger'> & { onSaved: () => void };

function RoleForm({ role, permissions, onSaved }: FormProps) {
    const form = useForm({
        name: role?.name ?? '',
        permissions: role?.permissions ?? [],
    });

    function submit(event: FormEvent) {
        event.preventDefault();
        const options = { preserveScroll: true, onSuccess: onSaved };

        if (role) {
            form.put(`/roles/${role.id}`, options);
        } else {
            form.post('/roles', options);
        }
    }

    function togglePermission(key: string, checked: boolean) {
        form.setData(
            'permissions',
            checked
                ? [...form.data.permissions, key]
                : form.data.permissions.filter((permission) => permission !== key),
        );
    }

    return (
        <form onSubmit={submit} className="grid gap-5" noValidate>
            <DialogHeader>
                <DialogTitle>{role ? `Change ${role.name}` : 'Add role'}</DialogTitle>
                <DialogDescription>
                    Choose what admins with this role can do. You can only give permissions that you have yourself.
                </DialogDescription>
            </DialogHeader>

            <div className="grid content-start gap-1.5">
                <Label htmlFor="role-name">Name</Label>
                <Input
                    id="role-name"
                    value={form.data.name}
                    onChange={(event) => form.setData('name', event.target.value)}
                    aria-invalid={form.errors.name ? true : undefined}
                    autoComplete="off"
                />
                <FieldError message={form.errors.name} />
            </div>

            <div className="grid gap-4">
                {groupPermissions(permissions).map(([group, options]) => (
                    <fieldset key={group} className="grid gap-2">
                        <legend className="mb-2 text-sm font-medium">{group}</legend>
                        {options.map((permission) => (
                            <Label key={permission.key} className="font-normal">
                                <Checkbox
                                    checked={form.data.permissions.includes(permission.key)}
                                    disabled={!permission.grantable}
                                    onCheckedChange={(checked) => togglePermission(permission.key, checked === true)}
                                />
                                {permission.label}
                            </Label>
                        ))}
                    </fieldset>
                ))}
                {form.errors.permissions && <FieldError message={form.errors.permissions} />}
            </div>

            <DialogFooter>
                <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
                <Button type="submit" disabled={form.processing}>
                    <PendingLabel
                        pending={form.processing}
                        idle={role ? 'Save changes' : 'Add role'}
                        busy="Saving..."
                    />
                </Button>
            </DialogFooter>
        </form>
    );
}
