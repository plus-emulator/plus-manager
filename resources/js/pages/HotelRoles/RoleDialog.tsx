import { useForm } from '@inertiajs/react';
import { useState, type FormEvent, type ReactElement } from 'react';

import { FieldError } from '@/components/field-error';
import { NativeSelect } from '@/components/native-select';
import { PendingLabel } from '@/components/pending-label';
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
import type { HotelRole } from './types';

type Props = { role?: HotelRole; trigger: ReactElement; onCreated?: (slug: string) => void };

export function RoleDialog({ role, trigger, onCreated }: Props) {
    const [open, setOpen] = useState(false);

    return (
        <Dialog open={open} onOpenChange={setOpen}>
            <DialogTrigger render={trigger} />
            <DialogContent className="grid-rows-1 sm:max-w-lg">
                <RoleForm
                    role={role}
                    onSaved={(slug) => {
                        setOpen(false);
                        onCreated?.(slug);
                    }}
                />
            </DialogContent>
        </Dialog>
    );
}

function Field({
    id,
    label,
    hint,
    error,
    children,
}: {
    id: string;
    label: string;
    hint?: string;
    error?: string;
    children: ReactElement;
}) {
    return (
        <div className="grid content-start gap-1.5">
            <Label htmlFor={id}>{label}</Label>
            {children}
            {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
            <FieldError message={error} />
        </div>
    );
}

function RoleForm({ role, onSaved }: { role?: HotelRole; onSaved: (slug: string) => void }) {
    const form = useForm({
        slug: role?.slug ?? '',
        name: role?.name ?? '',
        description: role?.description ?? '',
        weight: role?.weight ?? 10,
        security_level: role?.security_level ?? 1,
        badge_code: role?.badge_code ?? '',
        is_staff: role?.is_staff ?? false,
        is_hidden: role?.is_hidden ?? false,
        current_password: '',
    });
    const { data, errors } = form;

    function submit(event: FormEvent) {
        event.preventDefault();
        const options = {
            preserveScroll: true,
            preserveState: true,
            onSuccess: () => onSaved(data.slug),
            onFinish: () => form.setData('current_password', ''),
        };
        if (role) form.put(`/hotel-roles/${role.id}`, options);
        else form.post('/hotel-roles', options);
    }

    return (
        <form onSubmit={submit} className="grid min-h-0 grid-cols-1 grid-rows-[auto_minmax(5rem,1fr)_auto]" noValidate>
            <DialogHeader className="pb-4">
                <DialogTitle>{role ? `Change ${role.name}` : 'Add hotel role'}</DialogTitle>
            </DialogHeader>

            <div className="-mx-4 grid content-start gap-4 overflow-y-auto overscroll-contain border-t px-4 py-4">
                <DialogDescription>
                    {role
                        ? 'The slug stays the same, because catalogue pages and navigator searches use it.'
                        : 'Give permissions after you add the role. A new role gives nothing yet.'}
                </DialogDescription>

                {!role && (
                    <Field
                        id="hotel-role-slug"
                        label="Slug"
                        hint="Lowercase letters, numbers and _. You cannot change it later."
                        error={errors.slug}
                    >
                        <Input
                            id="hotel-role-slug"
                            value={data.slug}
                            onChange={(event) => form.setData('slug', event.target.value.toLowerCase())}
                            aria-invalid={errors.slug ? true : undefined}
                            autoComplete="off"
                            spellCheck={false}
                        />
                    </Field>
                )}

                <Field id="hotel-role-name" label="Name" hint="Players see this name." error={errors.name}>
                    <Input
                        id="hotel-role-name"
                        value={data.name}
                        onChange={(event) => form.setData('name', event.target.value)}
                        aria-invalid={errors.name ? true : undefined}
                        autoComplete="off"
                    />
                </Field>

                <Field id="hotel-role-description" label="Description" error={errors.description}>
                    <Input
                        id="hotel-role-description"
                        value={data.description}
                        onChange={(event) => form.setData('description', event.target.value)}
                        autoComplete="off"
                    />
                </Field>

                <div className="grid gap-4 sm:grid-cols-2">
                    <Field
                        id="hotel-role-weight"
                        label="Weight"
                        hint="A higher weight ranks higher."
                        error={errors.weight}
                    >
                        <Input
                            id="hotel-role-weight"
                            type="number"
                            inputMode="numeric"
                            min={0}
                            max={100000}
                            value={data.weight}
                            onChange={(event) => form.setData('weight', Number(event.target.value))}
                            aria-invalid={errors.weight ? true : undefined}
                        />
                    </Field>
                    <Field
                        id="hotel-role-level"
                        label="Security level"
                        hint="1 is a player, 7 is the owner."
                        error={errors.security_level}
                    >
                        <NativeSelect
                            id="hotel-role-level"
                            value={data.security_level}
                            onChange={(event) => form.setData('security_level', Number(event.target.value))}
                        >
                            {[1, 2, 3, 4, 5, 6, 7].map((level) => (
                                <option key={level} value={level}>
                                    {level}
                                </option>
                            ))}
                        </NativeSelect>
                    </Field>
                </div>

                <Field
                    id="hotel-role-badge"
                    label="Badge code"
                    hint="Players with this role get this badge. Leave it empty for no badge."
                    error={errors.badge_code}
                >
                    <Input
                        id="hotel-role-badge"
                        value={data.badge_code}
                        onChange={(event) => form.setData('badge_code', event.target.value)}
                        aria-invalid={errors.badge_code ? true : undefined}
                        autoComplete="off"
                        spellCheck={false}
                    />
                </Field>

                <div className="grid gap-1">
                    <Label className="min-h-8 cursor-pointer py-1 font-normal max-sm:min-h-11">
                        <Checkbox
                            checked={data.is_staff}
                            onCheckedChange={(checked) => form.setData('is_staff', checked === true)}
                        />
                        Staff role
                    </Label>
                    <Label className="min-h-8 cursor-pointer py-1 font-normal max-sm:min-h-11">
                        <Checkbox
                            checked={data.is_hidden}
                            onCheckedChange={(checked) => form.setData('is_hidden', checked === true)}
                        />
                        Hide the role from players
                    </Label>
                </div>

                <Field id="hotel-role-password" label="Your current password" error={errors.current_password}>
                    <Input
                        id="hotel-role-password"
                        type="password"
                        autoComplete="current-password"
                        value={data.current_password}
                        onChange={(event) => form.setData('current_password', event.target.value)}
                        aria-invalid={errors.current_password ? true : undefined}
                    />
                </Field>
            </div>

            <DialogFooter className="flex-row flex-wrap justify-end max-sm:*:grow">
                <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
                <Button type="submit" disabled={form.processing || data.current_password.length === 0}>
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
