import { router, useForm } from '@inertiajs/react';
import { Trash2Icon } from 'lucide-react';
import type { FormEvent } from 'react';

import { ConfirmDialog } from '@/components/confirm-dialog';
import { FieldError } from '@/components/field-error';
import { NativeSelect } from '@/components/native-select';
import { PackageUploadDialog } from '@/components/package-upload-dialog';
import { PageHeader } from '@/components/page-header';
import { PendingLabel } from '@/components/pending-label';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Label } from '@/components/ui/label';
import { Switch } from '@/components/ui/switch';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { useCan } from '@/hooks/use-can';
import { formatBytes, formatUnixTime } from '@/lib/format';
import type { Theme } from '@/types';

type Props = {
    configured: boolean;
    standard: boolean;
    settings_error: string | null;
    themes: Theme[];
    max_upload_mb: number;
};

export default function Index({ configured, standard, settings_error, themes, max_upload_mb }: Props) {
    const can = useCan();
    const manage = can('themes.manage');
    // A new key starts the settings form again from the saved settings after each save.
    const settingsKey = [
        standard,
        ...themes.filter((theme) => theme.active).map((theme) => `active:${theme.id}`),
        ...themes.filter((theme) => theme.choice).map((theme) => theme.id),
    ].join(',');

    return (
        <>
            <PageHeader
                title="Themes"
                description="Themes change the look of the hotel client. Players see a change when they load the hotel again."
                actions={
                    configured &&
                    manage && (
                        <PackageUploadDialog
                            url="/themes"
                            title="Upload a theme"
                            description="A .zip with theme.json at the top."
                            warning={
                                can('plugins.install')
                                    ? 'A theme with JavaScript or SVG files runs code in the browser of every player. Upload only themes you trust.'
                                    : 'Themes with JavaScript or SVG files are refused, because they run code. An admin who can upload plugins can upload them.'
                            }
                            accept=".zip"
                            maxMb={max_upload_mb}
                        />
                    )
                }
            />
            {!configured ? (
                <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                    No client folder is set. Set <code className="font-mono">CLIENT_PATH</code> in the panel settings to
                    the Volt folder that holds <code className="font-mono">themes/</code>.
                </section>
            ) : (
                <div className="grid gap-8">
                    {settings_error ? (
                        <Alert variant="destructive">
                            <AlertTitle>The client settings file could not be read</AlertTitle>
                            <AlertDescription>{settings_error}</AlertDescription>
                        </Alert>
                    ) : (
                        <ThemeSettings key={settingsKey} themes={themes} standard={standard} manage={manage} />
                    )}
                    <ThemeList themes={themes} manage={manage} />
                </div>
            )}
        </>
    );
}

function ThemeSettings({ themes, standard, manage }: { themes: Theme[]; standard: boolean; manage: boolean }) {
    const usable = themes.filter((theme) => theme.problem === null);
    const active = themes.find((theme) => theme.active)?.id ?? '';
    const choices = themes.filter((theme) => theme.choice).map((theme) => theme.id);
    const form = useForm({ active, choices, standard });

    function submit(event: FormEvent) {
        event.preventDefault();
        form.put('/themes/settings', { preserveScroll: true });
    }

    function toggleChoice(id: string, checked: boolean) {
        form.setData(
            'choices',
            checked ? [...form.data.choices, id] : form.data.choices.filter((choice) => choice !== id),
        );
    }

    return (
        <section className="grid gap-3">
            <div className="grid gap-1">
                <h2 className="font-semibold tracking-tight">Look of the hotel</h2>
                <p className="max-w-prose text-sm text-muted-foreground">
                    The default theme is what a player gets before picking one. Players can pick from the ticked themes
                    in the settings of the client.
                </p>
            </div>
            <form onSubmit={submit} className="grid gap-5 rounded-xl border bg-card p-6 shadow-xs" noValidate>
                <div className="grid max-w-sm content-start gap-1.5">
                    <Label htmlFor="theme-active">Default theme</Label>
                    <NativeSelect
                        id="theme-active"
                        value={form.data.active}
                        disabled={!manage}
                        onChange={(event) => form.setData('active', event.target.value)}
                        aria-invalid={form.errors.active ? true : undefined}
                    >
                        <option value="">Standard look</option>
                        {usable.map((theme) => (
                            <option key={theme.id} value={theme.id}>
                                {theme.name}
                            </option>
                        ))}
                    </NativeSelect>
                    <FieldError message={form.errors.active} />
                </div>

                <fieldset className="grid gap-3">
                    <legend className="mb-3 text-sm font-medium">Players can pick</legend>
                    {usable.length === 0 ? (
                        <p className="text-sm text-muted-foreground">There are no themes to pick yet.</p>
                    ) : (
                        <div className="grid gap-2 rounded-lg border p-3 sm:grid-cols-2">
                            {usable.map((theme) => (
                                <Label key={theme.id} className="font-normal">
                                    <Checkbox
                                        checked={form.data.choices.includes(theme.id)}
                                        disabled={!manage}
                                        onCheckedChange={(checked) => toggleChoice(theme.id, checked === true)}
                                    />
                                    {theme.name}
                                </Label>
                            ))}
                        </div>
                    )}
                    <FieldError message={form.errors.choices} />
                </fieldset>

                <Label className="items-start font-normal">
                    <Switch
                        checked={form.data.standard}
                        disabled={!manage}
                        onCheckedChange={(checked) => form.setData('standard', checked)}
                    />
                    <span className="grid gap-1">
                        <span className="font-medium">Players can pick the standard look</span>
                        <span className="text-muted-foreground">
                            When this is off, players pick only from the themes above.
                        </span>
                    </span>
                </Label>
                {form.errors.standard && <FieldError message={form.errors.standard} />}

                {manage && (
                    <div>
                        <Button type="submit" disabled={form.processing || !form.isDirty}>
                            <PendingLabel pending={form.processing} idle="Save" busy="Saving..." />
                        </Button>
                    </div>
                )}
            </form>
        </section>
    );
}

function ThemeList({ themes, manage }: { themes: Theme[]; manage: boolean }) {
    return (
        <section className="grid gap-3">
            <h2 className="font-semibold tracking-tight">Installed themes</h2>
            {themes.length === 0 ? (
                <p className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                    There are no themes in the themes folder yet.
                </p>
            ) : (
                <div className="rounded-xl border bg-card shadow-xs">
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Theme</TableHead>
                                <TableHead className="hidden sm:table-cell">Version</TableHead>
                                <TableHead className="hidden md:table-cell">Authors</TableHead>
                                <TableHead className="hidden text-right sm:table-cell">Size</TableHead>
                                <TableHead className="hidden lg:table-cell">Changed</TableHead>
                                <TableHead className="text-right">
                                    <span className="sr-only">Actions</span>
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {themes.map((theme) => (
                                <TableRow key={theme.id}>
                                    <TableCell className="whitespace-normal">
                                        <div className="flex flex-wrap items-center gap-2">
                                            <span className="font-medium">{theme.name}</span>
                                            {theme.active && <Badge variant="secondary">Default</Badge>}
                                            {theme.has_code && <Badge variant="outline">Has code</Badge>}
                                        </div>
                                        <div className="font-mono text-xs text-muted-foreground">{theme.id}</div>
                                        {theme.problem && (
                                            <div className="mt-0.5 text-xs text-destructive">{theme.problem}</div>
                                        )}
                                    </TableCell>
                                    <TableCell className="hidden text-muted-foreground tabular-nums sm:table-cell">
                                        {theme.version ?? '-'}
                                    </TableCell>
                                    <TableCell className="hidden max-w-xs text-sm whitespace-normal text-muted-foreground md:table-cell">
                                        {theme.authors.join(', ') || '-'}
                                    </TableCell>
                                    <TableCell className="hidden text-right text-muted-foreground tabular-nums sm:table-cell">
                                        {formatBytes(theme.size)}
                                    </TableCell>
                                    <TableCell className="hidden text-muted-foreground tabular-nums lg:table-cell">
                                        {formatUnixTime(theme.changed)}
                                    </TableCell>
                                    <TableCell className="text-right">
                                        {manage && (
                                            <ConfirmDialog
                                                trigger={
                                                    <Button
                                                        variant="ghost"
                                                        size="icon"
                                                        className="-mr-2"
                                                        aria-label={`Delete ${theme.name}`}
                                                    >
                                                        <Trash2Icon />
                                                    </Button>
                                                }
                                                title={`Delete the theme ${theme.name}?`}
                                                description="Players who use it get the default look again. The panel keeps a copy of the theme in its backups."
                                                confirmLabel="Delete theme"
                                                onConfirm={() =>
                                                    router.delete(`/themes/${theme.id}`, { preserveScroll: true })
                                                }
                                            />
                                        )}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                </div>
            )}
        </section>
    );
}
