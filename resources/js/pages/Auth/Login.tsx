import { Head, useForm, usePage } from '@inertiajs/react';
import { HotelIcon } from 'lucide-react';
import type { FormEvent } from 'react';

import { FieldError } from '@/components/field-error';
import { PendingLabel } from '@/components/pending-label';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';

export default function Login() {
    const demo = import.meta.env.MODE === 'demo';
    const { name } = usePage().props;
    const form = useForm({ username: '', password: '', remember: false });

    function submit(event: FormEvent) {
        event.preventDefault();
        form.post('/login', { onFinish: () => form.reset('password') });
    }

    return (
        <>
            <Head title="Log in" />
            <main className="flex min-h-svh items-center justify-center bg-sidebar px-4 py-12">
                <div className="grid w-full max-w-sm gap-6">
                    <div className="flex items-center gap-3">
                        <span className="flex size-10 shrink-0 items-center justify-center rounded-lg bg-primary text-primary-foreground">
                            <HotelIcon className="size-5" />
                        </span>
                        <div className="grid leading-tight">
                            <span className="font-semibold">{name}</span>
                            <span className="text-sm text-muted-foreground">Hotel control panel</span>
                        </div>
                    </div>
                    <form onSubmit={submit} className="grid gap-3 rounded-xl border bg-card p-6 shadow-xs" noValidate>
                        <div className="grid gap-1 pb-2">
                            <h1 className="text-lg font-semibold tracking-tight">Log in</h1>
                            <p className="text-sm text-muted-foreground">
                                {demo
                                    ? 'Continue as Demo owner. No password is needed.'
                                    : 'Use the admin account of your hotel.'}
                            </p>
                        </div>
                        {!demo && (
                            <>
                                <div className="grid content-start gap-1.5">
                                    <Label htmlFor="username">Username</Label>
                                    <Input
                                        id="username"
                                        name="username"
                                        autoComplete="username"
                                        autoFocus
                                        required
                                        value={form.data.username}
                                        onChange={(event) => form.setData('username', event.target.value)}
                                        aria-invalid={form.errors.username ? true : undefined}
                                    />
                                    <FieldError message={form.errors.username} />
                                </div>
                                <div className="grid content-start gap-1.5">
                                    <Label htmlFor="password">Password</Label>
                                    <Input
                                        id="password"
                                        name="password"
                                        type="password"
                                        autoComplete="current-password"
                                        required
                                        value={form.data.password}
                                        onChange={(event) => form.setData('password', event.target.value)}
                                        aria-invalid={form.errors.password ? true : undefined}
                                    />
                                    <FieldError message={form.errors.password} />
                                </div>
                                <Label className="font-normal">
                                    <Checkbox
                                        checked={form.data.remember}
                                        onCheckedChange={(checked) => form.setData('remember', checked === true)}
                                    />
                                    Keep me logged in on this device
                                </Label>
                            </>
                        )}
                        <Button type="submit" size="lg" disabled={form.processing}>
                            <PendingLabel pending={form.processing} idle="Log in" busy="Logging in..." />
                        </Button>
                    </form>
                </div>
            </main>
        </>
    );
}
