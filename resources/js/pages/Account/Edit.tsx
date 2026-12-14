import { Form, useForm, usePage } from '@inertiajs/react';

import { FieldError } from '@/components/field-error';
import { PendingLabel } from '@/components/pending-label';
import { PageHeader } from '@/components/page-header';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';

const demo = import.meta.env.MODE === 'demo';

const fields = [
    { name: 'current_password', label: 'Current password', autoComplete: 'current-password' },
    { name: 'password', label: 'New password', autoComplete: 'new-password' },
    { name: 'password_confirmation', label: 'Repeat new password', autoComplete: 'new-password' },
] as const;

export default function Edit({ twoFactorRequired }: { twoFactorRequired: boolean }) {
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
                {user?.is_super_admin && (
                    <TwoFactorPolicy key={String(twoFactorRequired)} required={twoFactorRequired} />
                )}
                {demo ? (
                    <p className="text-sm text-muted-foreground">
                        The demo account has no password. Log out and back in to try the sample login.
                    </p>
                ) : (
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
                )}
            </div>
        </>
    );
}

function TwoFactorPolicy({ required }: { required: boolean }) {
    const form = useForm({ required, current_password: '' });
    return (
        <form
            className="grid max-w-xl gap-3 rounded-xl border bg-card p-6 shadow-xs"
            onSubmit={(event) => {
                event.preventDefault();
                form.transform((data) => ({ ...data, required: data.required ? '1' : '0' }));
                form.put('/account/two-factor', {
                    preserveScroll: 'errors',
                    onFinish: () => form.reset('current_password'),
                });
            }}
        >
            <h2 className="font-semibold">Panel security</h2>
            <div className="flex items-center justify-between gap-4">
                <Label htmlFor="require-two-factor">Require two-factor authentication for all admins</Label>
                <Switch
                    id="require-two-factor"
                    aria-describedby="two-factor-policy"
                    checked={form.data.required}
                    disabled={form.processing}
                    onCheckedChange={(on) => {
                        form.clearErrors();
                        form.setData({ required: on, current_password: '' });
                    }}
                />
            </div>
            <p id="two-factor-policy" className="text-sm text-muted-foreground">
                {required
                    ? 'Every admin needs an authenticator app. Turning this off keeps two-factor authentication on for admins who already set it up.'
                    : 'Turning this on requires every admin, including you, to set up an authenticator app before continuing. This includes admins who are already logged in.'}
            </p>
            {form.data.required !== required && (
                <>
                    <div className="grid gap-1.5">
                        {demo ? (
                            <p className="text-sm text-muted-foreground">
                                This demo uses sample codes. You do not need a password or an authenticator app.
                            </p>
                        ) : (
                            <>
                                <Label htmlFor="policy-password">Confirm your current password</Label>
                                <Input
                                    id="policy-password"
                                    type="password"
                                    autoComplete="current-password"
                                    required
                                    value={form.data.current_password}
                                    onChange={(event) => form.setData('current_password', event.target.value)}
                                    aria-invalid={!!form.errors.current_password}
                                    className="max-sm:h-11"
                                />
                            </>
                        )}
                        {form.hasErrors && (
                            <p role="alert" className="text-sm text-destructive">
                                {Object.values(form.errors)[0]}
                            </p>
                        )}
                    </div>
                    <Button type="submit" className="justify-self-start max-sm:min-h-11" disabled={form.processing}>
                        <PendingLabel pending={form.processing} idle="Save panel security" busy="Saving..." />
                    </Button>
                </>
            )}
        </form>
    );
}
