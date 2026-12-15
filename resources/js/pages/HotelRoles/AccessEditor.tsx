import { SearchIcon, XIcon } from 'lucide-react';
import { useMemo, useState } from 'react';

import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { PasswordDialog, type Visit } from './PasswordDialog';
import { coveredBy, isPattern, type HotelRole, type LimitKey, type PermissionKey } from './types';

type Props = {
    role: HotelRole;
    keys: PermissionKey[];
    limitKeys: LimitKey[];
    canManage: boolean;
    canUseWildcards: boolean;
};

function groupByCategory(keys: PermissionKey[]) {
    const groups = new Map<string, PermissionKey[]>();
    for (const key of keys) groups.set(key.category, [...(groups.get(key.category) ?? []), key]);
    return [...groups];
}

function sameSet(left: string[], right: string[]) {
    return left.length === right.length && left.every((key) => right.includes(key));
}

function limitText(limits: Record<string, number>) {
    return Object.fromEntries(Object.entries(limits).map(([key, value]) => [key, String(value)]));
}

export function AccessEditor({ role, keys, limitKeys, canManage, canUseWildcards }: Props) {
    const [granted, setGranted] = useState(role.permissions);
    const [limits, setLimits] = useState<Record<string, string>>(limitText(role.limits));
    const [search, setSearch] = useState('');
    const [onlyGranted, setOnlyGranted] = useState(false);
    const [pattern, setPattern] = useState('');
    const [visit, setVisit] = useState<Visit | null>(null);

    const known = useMemo(() => new Set(keys.map((key) => key.key)), [keys]);
    const patterns = granted.filter(isPattern);
    const retired = granted.filter((key) => !isPattern(key) && !known.has(key));
    const needle = search.trim().toLowerCase();
    const filtering = needle.length > 0 || onlyGranted;
    const visible = keys.filter(
        (key) =>
            (!needle || key.key.includes(needle) || key.description.toLowerCase().includes(needle)) &&
            (!onlyGranted || granted.includes(key.key) || coveredBy(patterns, key.key)),
    );
    const limitRows = [
        ...limitKeys,
        ...Object.keys(role.limits)
            .filter((key) => !limitKeys.some((limit) => limit.key === key))
            .map((key) => ({ key, label: keys.find((item) => item.key === key)?.description ?? key, fallback: 0 })),
    ];
    const limitValues = Object.entries(limits)
        .filter(([, value]) => value.trim() !== '')
        .map(([key, value]) => ({ key, value: Number(value) }));
    const limitsChanged =
        limitValues.length !== Object.keys(role.limits).length ||
        limitValues.some(({ key, value }) => role.limits[key] !== value);
    const added = granted.filter((key) => !role.permissions.includes(key));
    const removed = role.permissions.filter((key) => !granted.includes(key));
    const changed = !sameSet(granted, role.permissions) || limitsChanged;
    const invalidLimit = limitValues.some(({ value }) => !Number.isInteger(value) || value < 0);

    function toggle(key: string, checked: boolean) {
        setGranted(checked ? [...granted, key] : granted.filter((item) => item !== key));
    }

    function addPattern() {
        const value = pattern.trim();
        if (!isPattern(value) || granted.includes(value)) return;
        setGranted([...granted, value]);
        setPattern('');
    }

    function reset() {
        setGranted(role.permissions);
        setLimits(limitText(role.limits));
    }

    function save() {
        setVisit({
            method: 'put',
            url: `/hotel-roles/${role.id}/access`,
            data: { original: role.permissions, permissions: granted, limits: limitValues },
        });
    }

    return (
        <div className="grid gap-6">
            <section className="grid gap-3" aria-labelledby="hotel-role-permissions">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <h3 id="hotel-role-permissions" className="text-base font-semibold">
                        Permissions
                    </h3>
                    <Label className="cursor-pointer font-normal">
                        <Switch checked={onlyGranted} onCheckedChange={setOnlyGranted} />
                        Only given permissions
                    </Label>
                </div>
                <div className="relative">
                    <SearchIcon className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
                    <Input
                        type="search"
                        value={search}
                        onChange={(event) => setSearch(event.target.value)}
                        placeholder="Search permissions"
                        aria-label="Search permissions"
                        className="pl-8"
                    />
                </div>

                {(patterns.length > 0 || (canUseWildcards && !needle)) && (
                    <div className="grid gap-2 rounded-lg border border-dashed p-3">
                        <p className="text-sm">
                            <span className="font-medium">Patterns.</span>{' '}
                            <span className="text-muted-foreground">
                                <code>*</code> gives every permission. <code>room.*</code> gives every permission that
                                starts with <code>room.</code>, also future ones.
                            </span>
                        </p>
                        {patterns.length > 0 && (
                            <div className="flex flex-wrap gap-1.5">
                                {patterns.map((key) => (
                                    <Badge key={key} variant="secondary" className="font-mono">
                                        {key}
                                        {canManage && canUseWildcards && (
                                            <button
                                                type="button"
                                                onClick={() => toggle(key, false)}
                                                aria-label={`Remove ${key}`}
                                                className="-mr-1 rounded-sm hover:text-destructive"
                                            >
                                                <XIcon className="size-3" />
                                            </button>
                                        )}
                                    </Badge>
                                ))}
                            </div>
                        )}
                        {canManage && canUseWildcards && (
                            <div className="flex gap-2">
                                <Input
                                    value={pattern}
                                    onChange={(event) => setPattern(event.target.value)}
                                    onKeyDown={(event) => {
                                        if (event.key === 'Enter') {
                                            event.preventDefault();
                                            addPattern();
                                        }
                                    }}
                                    placeholder="room.*"
                                    aria-label="New pattern"
                                    className="font-mono"
                                    spellCheck={false}
                                />
                                <Button
                                    type="button"
                                    variant="outline"
                                    onClick={addPattern}
                                    disabled={!isPattern(pattern.trim())}
                                >
                                    Add pattern
                                </Button>
                            </div>
                        )}
                        {canManage && !canUseWildcards && (
                            <p className="text-xs text-muted-foreground">Only a super admin can change patterns.</p>
                        )}
                    </div>
                )}

                {visible.length === 0 && (
                    <p className="rounded-lg border p-4 text-sm text-muted-foreground">No permission matches.</p>
                )}
                <div className="grid gap-3">
                    {groupByCategory(visible).map(([category, items]) => {
                        const given = keys.filter(
                            (key) =>
                                key.category === category &&
                                (granted.includes(key.key) || coveredBy(patterns, key.key) !== undefined),
                        ).length;
                        const total = keys.filter((key) => key.category === category).length;
                        return (
                            <details
                                key={`${category}:${filtering}`}
                                open={filtering || undefined}
                                className="group min-w-0 rounded-lg border px-3"
                            >
                                <summary className="flex min-h-10 cursor-pointer items-center justify-between gap-2 text-sm font-medium max-sm:min-h-11">
                                    {category}
                                    <span className="font-normal text-muted-foreground tabular-nums">
                                        {given} of {total}
                                    </span>
                                </summary>
                                <div className="grid pb-2">
                                    {items.map((key) => {
                                        const pattern = coveredBy(patterns, key.key);
                                        return (
                                            <Label
                                                key={key.key}
                                                className="min-h-9 cursor-pointer items-start py-1.5 font-normal leading-5 has-disabled:cursor-default max-sm:min-h-11"
                                            >
                                                <Checkbox
                                                    className="mt-0.5"
                                                    checked={granted.includes(key.key) || pattern !== undefined}
                                                    disabled={
                                                        !canManage ||
                                                        (pattern !== undefined && !granted.includes(key.key))
                                                    }
                                                    onCheckedChange={(checked) => toggle(key.key, checked === true)}
                                                />
                                                <span className="grid min-w-0">
                                                    <span className="font-mono text-xs break-all">{key.key}</span>
                                                    <span className="text-muted-foreground">{key.description}</span>
                                                    {pattern && !granted.includes(key.key) && (
                                                        <span className="text-xs text-muted-foreground">
                                                            Given by <code>{pattern}</code>
                                                        </span>
                                                    )}
                                                </span>
                                            </Label>
                                        );
                                    })}
                                </div>
                            </details>
                        );
                    })}
                </div>

                {retired.length > 0 && (
                    <fieldset className="grid min-w-0 rounded-lg border border-amber-500/40 px-3 pt-1 pb-2">
                        <legend className="px-1 text-sm font-medium">Not used by the emulator</legend>
                        <p className="pb-1 text-xs text-muted-foreground">
                            The emulator does not know these keys now, for example from a removed plugin. They stay
                            until you remove them.
                        </p>
                        {retired.map((key) => (
                            <Label key={key} className="min-h-9 cursor-pointer py-1 font-normal max-sm:min-h-11">
                                <Checkbox
                                    checked
                                    disabled={!canManage}
                                    onCheckedChange={(checked) => toggle(key, checked === true)}
                                />
                                <span className="font-mono text-xs break-all">{key}</span>
                            </Label>
                        ))}
                    </fieldset>
                )}
            </section>

            <section className="grid gap-3" aria-labelledby="hotel-role-limits">
                <div className="grid gap-1">
                    <h3 id="hotel-role-limits" className="text-base font-semibold">
                        Numbers
                    </h3>
                    <p className="text-sm text-muted-foreground">
                        A player gets the highest number of all their roles. Leave a field empty to use the hotel
                        default.
                    </p>
                </div>
                <div className="grid gap-x-4 gap-y-3 sm:grid-cols-2">
                    {limitRows.map((limit) => (
                        <div key={limit.key} className="grid content-start gap-1">
                            <Label htmlFor={`limit-${limit.key}`} className="font-normal">
                                {limit.label}
                            </Label>
                            <Input
                                id={`limit-${limit.key}`}
                                type="number"
                                inputMode="numeric"
                                min={0}
                                value={limits[limit.key] ?? ''}
                                placeholder={`Default ${limit.fallback}`}
                                disabled={!canManage}
                                onChange={(event) => setLimits({ ...limits, [limit.key]: event.target.value })}
                            />
                            <span className="font-mono text-xs text-muted-foreground">{limit.key}</span>
                        </div>
                    ))}
                </div>
            </section>

            {canManage && (
                <div className="sticky bottom-0 -mx-4 flex flex-wrap items-center justify-between gap-3 border-t bg-card/95 px-4 py-3 backdrop-blur supports-backdrop-filter:bg-card/80">
                    <p className="text-sm text-muted-foreground" aria-live="polite">
                        {changed
                            ? `${added.length} added, ${removed.length} removed${limitsChanged ? ', numbers changed' : ''}`
                            : 'No changes'}
                    </p>
                    <div className="flex gap-2 max-sm:grow max-sm:*:grow">
                        <Button type="button" variant="outline" onClick={reset} disabled={!changed}>
                            Undo
                        </Button>
                        <Button type="button" onClick={save} disabled={!changed || invalidLimit}>
                            Save permissions
                        </Button>
                    </div>
                </div>
            )}

            <PasswordDialog
                visit={visit}
                title={`Save the permissions of ${role.name}?`}
                confirmLabel="Save permissions"
                onClose={() => setVisit(null)}
            >
                <ChangeSummary added={added} removed={removed} limitsChanged={limitsChanged} slug={role.slug} />
            </PasswordDialog>
        </div>
    );
}

function ChangeSummary({
    added,
    removed,
    limitsChanged,
    slug,
}: {
    added: string[];
    removed: string[];
    limitsChanged: boolean;
    slug: string;
}) {
    return (
        <div className="grid gap-2">
            {slug === 'default' && added.length > 0 && (
                <p className="font-medium text-foreground">
                    Every player holds this role and gets the new permissions.
                </p>
            )}
            {added.some(isPattern) && (
                <p className="font-medium text-foreground">A pattern also gives permissions that plugins add later.</p>
            )}
            {added.length > 0 && <KeyList label="Added" keys={added} />}
            {removed.length > 0 && <KeyList label="Removed" keys={removed} />}
            {limitsChanged && <p>The numbers change too.</p>}
            <p>Online players get the change when the ranks reload.</p>
        </div>
    );
}

function KeyList({ label, keys }: { label: string; keys: string[] }) {
    const shown = keys.slice(0, 8);
    return (
        <p>
            {label}: <span className="font-mono text-xs break-all">{shown.join(', ')}</span>
            {keys.length > shown.length && ` and ${keys.length - shown.length} more`}
        </p>
    );
}
