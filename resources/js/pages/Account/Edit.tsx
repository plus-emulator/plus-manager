import { Form, usePage } from '@inertiajs/react';

import { FieldError } from '@/components/field-error';
import { PendingLabel } from '@/components/pending-label';
import { PageHeader } from '@/components/page-header';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';

const fields = [
    { name: 'current_password', label: 'Current password', autoComplete: 'current-password' },
    { name: 'password', label: 'New password', autoComplete: 'new-password' },
    { name: 'password_confirmation', label: 'Repeat new password', autoComplete: 'new-password' },
] as const;

export default function Edit() {
    const { user } = usePage().props.auth;

    return (
        <>
            <PageHeader title="Account" description="Your own login details." />
            <div className="grid gap-6">
                {user && (
                    <dl className="grid max-w-xl gap-3 rounded-xl border bg-card p-6 text-sm shadow-xs sm:grid-cols-[10rem_1fr]">
                        <dt className="text-muted-foreground">Name</dt>
                        <dd className="font-medium">{user.name}</dd>
                        <dt className="text-muted-foreground">Username</dt>
                        <dd className="font-medium">{user.username}</dd>
                    </dl>
                )}
                <Form
                    action="/account/password"
                    method="put"
                    options={{ preserveScroll: true }}
                    resetOnSuccess
                    resetOnError
                    className="grid max-w-xl gap-3 rounded-xl border bg-card p-6 shadow-xs"
                >
                    {({ errors, processing }) => (
                        <>
                            <div className="grid gap-1 pb-2">
                                <h2 className="font-semibold">Change password</h2>
                                <p className="text-sm text-muted-foreground">
                                    Choose a strong password that you do not use anywhere else.
                                </p>
                            </div>
                            {fields.map((field) => (
                                <div key={field.name} className="grid content-start gap-1.5">
                                    <Label htmlFor={field.name}>{field.label}</Label>
                                    <Input
                                        id={field.name}
                                        name={field.name}
                                        type="password"
                                        autoComplete={field.autoComplete}
                                        aria-invalid={errors[field.name] ? true : undefined}
                                    />
                                    <FieldError message={errors[field.name]} />
                                </div>
                            ))}
                            <div>
                                <Button type="submit" disabled={processing}>
                                    <PendingLabel pending={processing} idle="Change password" busy="Saving..." />
                                </Button>
                            </div>
                        </>
                    )}
                </Form>
            </div>
        </>
    );
}
