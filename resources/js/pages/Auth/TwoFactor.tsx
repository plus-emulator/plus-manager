import { Form, Head, router, usePage } from '@inertiajs/react';
import { QrCodeIcon } from 'lucide-react';

import { NativeSelect } from '@/components/native-select';
import { PendingLabel } from '@/components/pending-label';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';

type Setup = { secret: string; qr: string };

export default function TwoFactor({ setup, demoCodes }: { setup: Setup | null; demoCodes?: string[] }) {
    const demo = import.meta.env.MODE === 'demo';
    const { name } = usePage().props;
    const title = setup ? 'Set up two-factor authentication' : 'Verify your login';

    return (
        <>
            <Head title={title} />
            <main className="flex min-h-svh items-center justify-center bg-sidebar px-4 py-8">
                <div className="grid w-full max-w-sm gap-4 rounded-xl border bg-card p-5 shadow-xs sm:p-6">
                    <div className="grid gap-1">
                        <p className="text-sm text-muted-foreground">{name}</p>
                        <h1 className="text-lg font-semibold tracking-tight">{title}</h1>
                        <p className="text-sm text-muted-foreground">
                            {demo
                                ? 'Choose a sample code to try verification in this tab. No authenticator app is needed.'
                                : setup
                                  ? 'Scan the QR code with your authenticator app or enter the setup key manually. Keep both private.'
                                  : 'Enter the six-digit code from your authenticator app or a single-use recovery code.'}
                        </p>
                    </div>
                    {setup && (
                        <div className="grid gap-2 text-sm">
                            {demo ? (
                                <QrCodeIcon
                                    aria-label="Sample QR code"
                                    className="size-32 justify-self-center text-muted-foreground"
                                />
                            ) : (
                                <img
                                    className="w-48 justify-self-center rounded-lg bg-white p-2"
                                    src={setup.qr}
                                    alt="Scan to add this account to your authenticator app"
                                />
                            )}
                            <details>
                                <summary className="cursor-pointer font-medium">Show setup key</summary>
                                <code className="mt-2 block rounded-lg bg-muted p-2 wrap-anywhere select-all">
                                    {setup.secret}
                                </code>
                            </details>
                        </div>
                    )}
                    <Form action="/two-factor" method="post" options={{ replace: true }} resetOnError resetOnSuccess>
                        {({ errors, processing }) => (
                            <div className="grid gap-4">
                                {setup && !demo && (
                                    <div className="grid gap-1.5">
                                        <Label htmlFor="current_password">Current password</Label>
                                        <Input
                                            id="current_password"
                                            type="password"
                                            name="current_password"
                                            required
                                            autoComplete="current-password"
                                            aria-invalid={!!errors.current_password}
                                            className="max-sm:h-11"
                                        />
                                    </div>
                                )}
                                <div className="grid gap-1.5">
                                    <Label htmlFor="code">{setup ? 'Six-digit code' : 'Login or recovery code'}</Label>
                                    {demo ? (
                                        <NativeSelect
                                            id="code"
                                            name="code"
                                            required
                                            aria-invalid={!!errors.code}
                                            className="max-sm:h-11"
                                        >
                                            {demoCodes?.map((code) => (
                                                <option key={code} value={code}>
                                                    {code}
                                                </option>
                                            ))}
                                            <option value="000000">000000 (invalid example)</option>
                                        </NativeSelect>
                                    ) : (
                                        <Input
                                            id="code"
                                            name="code"
                                            required
                                            autoComplete="one-time-code"
                                            inputMode={setup ? 'numeric' : 'text'}
                                            autoCapitalize="off"
                                            spellCheck={false}
                                            aria-invalid={!!errors.code}
                                            className="font-mono max-sm:h-11"
                                        />
                                    )}
                                    {Object.values(errors).map((error) => (
                                        <p key={error} role="alert" className="text-sm text-destructive">
                                            {error}
                                        </p>
                                    ))}
                                </div>
                                <Button type="submit" size="lg" className="max-sm:h-11" disabled={processing}>
                                    <PendingLabel pending={processing} idle="Verify code" busy="Verifying..." />
                                </Button>
                            </div>
                        )}
                    </Form>
                    <Button variant="ghost" className="max-sm:h-11" onClick={() => router.post('/logout')}>
                        Log out
                    </Button>
                </div>
            </main>
        </>
    );
}
