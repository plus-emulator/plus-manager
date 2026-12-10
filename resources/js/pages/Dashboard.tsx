import { Link, usePage } from '@inertiajs/react';

import { EmulatorStatusPanel } from '@/components/emulator-status';
import { PageHeader } from '@/components/page-header';
import { Button } from '@/components/ui/button';
import type { EmulatorStatus } from '@/types';

type Props = { emulator: EmulatorStatus | null };

export default function Dashboard({ emulator }: Props) {
    const { auth } = usePage().props;
    const firstName = auth.user?.name.split(' ')[0];

    return (
        <>
            <PageHeader
                title="Dashboard"
                description={
                    firstName
                        ? `Welcome back, ${firstName}. Here you control your hotel without a server shell.`
                        : 'Here you control your hotel without a server shell.'
                }
            />
            {emulator ? (
                <EmulatorStatusPanel
                    emulator={emulator}
                    actions={
                        <Button variant="outline" nativeButton={false} render={<Link href="/emulator" />}>
                            Open emulator
                        </Button>
                    }
                />
            ) : (
                <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                    <p className="max-w-prose">
                        Use the menu on the left to open the parts of the panel you have access to. Ask a super admin if
                        you need more access.
                    </p>
                </section>
            )}
        </>
    );
}
