import { PencilIcon, PlusIcon, Trash2Icon } from 'lucide-react';
import { useState } from 'react';

import { Notice } from '@/components/hotel-editor';
import { PageHeader } from '@/components/page-header';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { cn } from '@/lib/utils';
import { AccessEditor } from './AccessEditor';
import { PasswordDialog, type Visit } from './PasswordDialog';
import { RoleDialog } from './RoleDialog';
import type { HotelRole, HotelRoles } from './types';

type Props = {
    hotel: HotelRoles | null;
    problem: string | null;
    can_manage: boolean;
    can_use_wildcards: boolean;
};

function members(role: HotelRole) {
    if (role.slug === 'default') return 'Every player';
    return role.members === 1 ? '1 player' : `${role.members} players`;
}

export default function Index({ hotel, problem, can_manage, can_use_wildcards }: Props) {
    const [selected, setSelected] = useState(hotel?.roles[0]?.slug);
    const role = hotel?.roles.find((item) => item.slug === selected) ?? hotel?.roles[0];

    return (
        <>
            <PageHeader
                title="Hotel roles"
                description="Roles decide what players can do in the hotel. Every player holds the default role. Players get changes when the ranks reload."
                actions={
                    hotel &&
                    can_manage && (
                        <RoleDialog
                            onCreated={setSelected}
                            trigger={
                                <Button>
                                    <PlusIcon />
                                    Add role
                                </Button>
                            }
                        />
                    )
                }
            />
            {!hotel || !role ? (
                <Notice>{problem ?? 'The hotel has no roles. Run the emulator once to create them.'}</Notice>
            ) : (
                <div className="grid items-start gap-4 lg:grid-cols-[17rem_minmax(0,1fr)]">
                    <nav
                        aria-label="Hotel roles"
                        className="rounded-xl border bg-card p-1.5 shadow-xs lg:sticky lg:top-4"
                    >
                        <ul className="grid gap-0.5 max-lg:max-h-64 max-lg:overflow-y-auto">
                            {hotel.roles.map((item) => (
                                <li key={item.id}>
                                    <button
                                        type="button"
                                        onClick={() => setSelected(item.slug)}
                                        aria-current={item.id === role.id ? 'true' : undefined}
                                        className={cn(
                                            'grid w-full gap-0.5 rounded-lg px-3 py-2 text-left text-sm transition-colors hover:bg-muted max-sm:min-h-11',
                                            item.id === role.id && 'bg-muted',
                                        )}
                                    >
                                        <span className="flex items-center justify-between gap-2">
                                            <span className="truncate font-medium">{item.name}</span>
                                            <span className="text-xs text-muted-foreground tabular-nums">
                                                {item.weight}
                                            </span>
                                        </span>
                                        <span className="truncate text-xs text-muted-foreground">
                                            {members(item)} · {item.permissions.length}{' '}
                                            {item.permissions.length === 1 ? 'permission' : 'permissions'}
                                        </span>
                                    </button>
                                </li>
                            ))}
                        </ul>
                    </nav>
                    <RolePanel
                        key={`${role.id}:${role.permissions.join(',')}:${JSON.stringify(role.limits)}`}
                        role={role}
                        hotel={hotel}
                        canManage={can_manage}
                        canUseWildcards={can_use_wildcards}
                        onDeleted={() => setSelected(hotel.roles[0]?.slug)}
                    />
                </div>
            )}
        </>
    );
}

type PanelProps = {
    role: HotelRole;
    hotel: HotelRoles;
    canManage: boolean;
    canUseWildcards: boolean;
    onDeleted: () => void;
};

function RolePanel({ role, hotel, canManage, canUseWildcards, onDeleted }: PanelProps) {
    const [removal, setRemoval] = useState<Visit | null>(null);

    return (
        <section aria-labelledby="hotel-role-title" className="grid gap-5 rounded-xl border bg-card p-4 shadow-xs">
            <header className="flex flex-wrap items-start justify-between gap-3">
                <div className="grid gap-1.5">
                    <h2 id="hotel-role-title" className="text-lg font-semibold">
                        {role.name}{' '}
                        <span className="font-mono text-sm font-normal text-muted-foreground">{role.slug}</span>
                    </h2>
                    {role.description && <p className="text-sm text-muted-foreground">{role.description}</p>}
                    <div className="flex flex-wrap gap-1.5">
                        <Badge variant="outline">Weight {role.weight}</Badge>
                        <Badge variant="outline">Security level {role.security_level}</Badge>
                        <Badge variant="outline">{members(role)}</Badge>
                        {role.badge_code && <Badge variant="outline">Badge {role.badge_code}</Badge>}
                        {role.is_staff && <Badge variant="secondary">Staff</Badge>}
                        {role.is_hidden && <Badge variant="secondary">Hidden</Badge>}
                    </div>
                </div>
                {canManage && (
                    <div className="flex gap-1">
                        <RoleDialog
                            role={role}
                            trigger={
                                <Button variant="outline" size="sm">
                                    <PencilIcon />
                                    Change
                                </Button>
                            }
                        />
                        {role.slug !== 'default' && (
                            <Button
                                variant="outline"
                                size="sm"
                                onClick={() =>
                                    setRemoval({ method: 'delete', url: `/hotel-roles/${role.id}`, data: {} })
                                }
                            >
                                <Trash2Icon />
                                Delete
                            </Button>
                        )}
                    </div>
                )}
            </header>

            <AccessEditor
                role={role}
                keys={hotel.keys}
                limitKeys={hotel.limit_keys}
                canManage={canManage}
                canUseWildcards={canUseWildcards}
            />

            <PasswordDialog
                visit={removal}
                title={`Delete the role ${role.name}?`}
                confirmLabel="Delete role"
                destructive
                onClose={() => setRemoval(null)}
                onSaved={onDeleted}
            >
                <p>
                    {role.members === 1 ? '1 player loses' : `${role.members} players lose`} this role and its
                    permissions. You cannot undo this.
                </p>
            </PasswordDialog>
        </section>
    );
}
