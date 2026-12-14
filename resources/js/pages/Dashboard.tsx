import { Link, usePage, usePoll } from '@inertiajs/react';

import { EmulatorStatusPanel } from '@/components/emulator-status';
import { PageHeader } from '@/components/page-header';
import { ServerResources } from '@/components/server-resources';
import { Button } from '@/components/ui/button';
import type { EmulatorStatus, Resources } from '@/types';

type Props = { emulator: EmulatorStatus | null; resources: Resources | null };

export default function Dashboard({ emulator, resources }: Props) {
    const { auth } = usePage().props;
    const firstName = auth.user?.name.split(' ')[0];

    usePoll(5_000, { only: ['emulator', 'resources'] }, { autoStart: resources !== null || emulator !== null });

    return (
        <>
            <PageHeader
                title="Dashboard"
                description={
                    import.meta.env.MODE === 'demo'
                        ? 'Try a sample hotel. Imports and server controls are simulated. Refresh this tab to start again.'
                        : firstName
                          ? `Welcome back, ${firstName}. Here you control your hotel without a server shell.`
                          : 'Here you control your hotel without a server shell.'
                }
            />
            <div className="grid gap-8">
                {emulator && (
                    <EmulatorStatusPanel
                        emulator={emulator}
                        actions={
                            <Button variant="outline" nativeButton={false} render={<Link href="/emulator" />}>
                                Open emulator
                            </Button>
                        }
                    />
                )}
                {resources && (
                    <section className="grid gap-3">
                        <div className="flex items-baseline justify-between gap-4">
                            <h2 className="font-semibold tracking-tight">Server</h2>
                            <Link href="/server" className="text-sm text-muted-foreground hover:underline">
                                Services and disks
                            </Link>
                        </div>
                        <ServerResources resources={resources} />
                    </section>
                )}
                {!emulator && !resources && (
                    <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                        <p className="max-w-prose">
                            Use the menu on the left to open the parts of the panel you have access to. Ask a super
                            admin if you need more access.
                        </p>
                    </section>
                )}
            </div>
        </>
    );
}
