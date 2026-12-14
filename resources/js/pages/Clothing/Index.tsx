import { DemoPreview } from '@/demo/preview';
import { Link, router, useForm } from '@inertiajs/react';
import { PencilIcon, SearchIcon, UploadIcon } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { AssetPreview } from '@/components/asset-preview';
import { FieldError } from '@/components/field-error';
import { NativeSelect } from '@/components/native-select';
import { PageHeader } from '@/components/page-header';
import { PendingLabel } from '@/components/pending-label';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Badge } from '@/components/ui/badge';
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
import { CustomSet } from './CustomSet';
import { useCan } from '@/hooks/use-can';

type ClothingSet = {
    id: number;
    kind: string;
    gender: string;
    club: number;
    selectable: boolean;
    sellable: boolean;
    libraries: string[];
};

type Library = {
    name: string;
    revision: string;
    wearable: boolean;
    downloadable: boolean;
    pending: boolean;
    preview: string | null;
    installed: boolean;
};

export type Pending = { name: string; revision: string; parts: { type: string; id: number }[] };
export type SetType = { type: string; paletteId: number };

type Props = {
    pending?: Pending[];
    setTypes: SetType[];
    remote: boolean;
    search: string;
    page: number;
    last_page: number;
    total: number;
    converter: boolean;
    problem: string | null;
    sets: ClothingSet[];
    libraries: Library[];
};

function browse(remote: boolean, search = '', page = 1) {
    const query = new URLSearchParams();
    if (remote) query.set('source', 'habboassets');
    if (search) query.set('search', search);
    if (page > 1) query.set('page', String(page));
    return query.size ? `/clothing?${query.toString()}` : '/clothing';
}

export default function Index({
    remote,
    search,
    page,
    last_page,
    total,
    converter,
    problem,
    sets,
    libraries,
    pending = [],
    setTypes,
}: Props) {
    const can = useCan();
    const manage = can('clothing.manage');
    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const value = new FormData(event.currentTarget).get('search');
        router.get(browse(remote, typeof value === 'string' ? value.trim() : ''));
    }

    return (
        <>
            <PageHeader
                title="Clothing"
                description="Choose which outfits players can wear. Restart the emulator and reload the client after making changes."
                actions={import.meta.env.MODE !== 'demo' && manage && !problem && <Upload converter={converter} />}
            />
            <div className="grid min-w-0 gap-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <nav aria-label="Clothing source" className="flex gap-1">
                        {[false, true].map((value) => (
                            <Button
                                key={String(value)}
                                className="max-sm:min-h-11"
                                variant={remote === value ? 'secondary' : 'ghost'}
                                nativeButton={false}
                                render={
                                    <Link href={browse(value)} aria-current={remote === value ? 'page' : undefined} />
                                }
                            >
                                {value ? 'HabboAssets' : 'Installed'}
                            </Button>
                        ))}
                    </nav>
                    <form
                        key={browse(remote, search)}
                        className="flex min-w-0 items-center gap-2 max-sm:w-full"
                        onSubmit={submit}
                        role="search"
                    >
                        <Input
                            name="search"
                            defaultValue={search}
                            type="search"
                            maxLength={64}
                            className="max-sm:min-h-11 sm:w-64"
                            aria-label="Search clothing"
                            placeholder={remote ? 'Search library names' : 'Library name or set ID'}
                        />
                        <Button
                            type="submit"
                            className="max-sm:size-11"
                            size="icon"
                            variant="outline"
                            aria-label="Search"
                        >
                            <SearchIcon />
                        </Button>
                    </form>
                </div>
                {problem ? (
                    <Alert variant="destructive">
                        <AlertTitle>Clothing unavailable</AlertTitle>
                        <AlertDescription>{problem}</AlertDescription>
                    </Alert>
                ) : (
                    <>
                        <div className="flex flex-wrap items-center justify-between gap-3 text-sm text-muted-foreground tabular-nums">
                            <span>
                                {total.toLocaleString()} {remote ? 'libraries' : 'sets'}
                            </span>
                            {(last_page > 1 || page > 1) && (
                                <nav aria-label="Clothing pages" className="flex items-center gap-2">
                                    <Button
                                        className="max-sm:min-h-11"
                                        variant="outline"
                                        disabled={page <= 1}
                                        onClick={() => router.get(browse(remote, search, page - 1))}
                                    >
                                        Previous
                                    </Button>
                                    {page} / {last_page}
                                    <Button
                                        className="max-sm:min-h-11"
                                        variant="outline"
                                        disabled={page >= last_page}
                                        onClick={() => router.get(browse(remote, search, page + 1))}
                                    >
                                        Next
                                    </Button>
                                </nav>
                            )}
                        </div>
                        {remote && manage && !converter && (
                            <Alert>
                                <AlertTitle>Sync needs a converter</AlertTitle>
                                <AlertDescription>
                                    Set HAB_CONVERTER to the hab-converter executable. You can still upload .hab files.
                                </AlertDescription>
                            </Alert>
                        )}
                        {!remote && pending.length > 0 && (
                            <details
                                open={pending.length <= 6 || !sets.length}
                                className="rounded-xl border bg-card text-sm"
                            >
                                <summary className="cursor-pointer p-4 font-medium">
                                    Awaiting set data ({pending.length})
                                </summary>
                                <p className="px-4 pb-3 text-muted-foreground">
                                    Create a custom set from the saved parts or upload matching set data.
                                </p>
                                <ul className="max-h-96 divide-y overflow-y-auto">
                                    {pending.map((item) => (
                                        <li
                                            key={item.name}
                                            className="flex flex-wrap items-center justify-between gap-3 p-4"
                                        >
                                            <div className="min-w-0 flex-1 wrap-anywhere">
                                                <p className="font-medium">{item.name}</p>
                                                <p className="text-xs text-muted-foreground">
                                                    {item.revision === '%%REVISION%%' ? (
                                                        'Saved as artwork. The source has no valid revision.'
                                                    ) : (
                                                        <>
                                                            Revision {item.revision} ·{' '}
                                                            {item.parts.length
                                                                ? item.parts
                                                                      .map((part) => `${part.type}-${part.id}`)
                                                                      .join(', ')
                                                                : 'Upload the original bundle with its full figure map and set data.'}
                                                        </>
                                                    )}
                                                </p>
                                            </div>
                                            {manage && item.parts.length > 0 && (
                                                <div className="flex flex-wrap gap-2 max-sm:w-full">
                                                    <CustomSet library={item} palettes={setTypes} />
                                                    <Activate item={item} />
                                                </div>
                                            )}
                                        </li>
                                    ))}
                                </ul>
                            </details>
                        )}
                        {!sets.length && !libraries.length ? (
                            pending.length ? null : (
                                <p className="rounded-xl border bg-card p-6 text-sm text-muted-foreground">
                                    No clothing found. Try another search.
                                </p>
                            )
                        ) : remote ? (
                            <Sync
                                key={browse(remote, search, page)}
                                libraries={libraries}
                                manage={manage && converter}
                            />
                        ) : (
                            <ul className="divide-y rounded-xl border bg-card shadow-xs">
                                {sets.map((set) => (
                                    <li key={`${set.kind}-${set.id}`} className="flex min-w-0 items-center gap-3 p-4">
                                        {import.meta.env.MODE === 'demo' ? (
                                            <DemoPreview name={set.libraries[0]} />
                                        ) : (
                                            <AssetPreview
                                                name={set.libraries.join(', ') || `${set.kind}-${set.id}`}
                                                fullSize={
                                                    set.libraries.length === 1
                                                        ? `https://www.habboassets.com/imaging/clothing/${encodeURIComponent(set.libraries[0])}.png?set=${set.id}`
                                                        : `https://www.habboassets.com/imaging/clothing/set/${set.id}.png`
                                                }
                                            />
                                        )}
                                        <div className="min-w-0 flex-1">
                                            <h2 className="text-sm font-medium wrap-anywhere">
                                                {set.libraries.join(', ') || 'Unmapped set'}
                                            </h2>
                                            <div className="mt-1 flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                                                <span className="font-mono">
                                                    {set.kind}-{set.id}
                                                </span>
                                                <span>
                                                    {set.gender === 'U'
                                                        ? 'Unisex'
                                                        : set.gender === 'F'
                                                          ? 'Female'
                                                          : 'Male'}
                                                </span>
                                                <Badge variant={set.selectable ? 'secondary' : 'outline'}>
                                                    {set.selectable ? 'Visible' : 'Hidden'}
                                                </Badge>
                                                {set.sellable && <Badge variant="outline">Ownership required</Badge>}
                                                {set.club > 0 && <Badge variant="outline">Club level {set.club}</Badge>}
                                            </div>
                                        </div>
                                        {manage && <Edit set={set} />}
                                    </li>
                                ))}
                            </ul>
                        )}
                    </>
                )}
            </div>
        </>
    );
}

function Edit({ set }: { set: ClothingSet }) {
    const [open, setOpen] = useState(false);
    const form = useForm({ club: set.club, selectable: set.selectable, sellable: set.sellable });
    const id = `${set.kind}-${set.id}`;
    function change(next: boolean) {
        if (form.processing) return;
        setOpen(next);
        if (next) {
            form.setData({ club: set.club, selectable: set.selectable, sellable: set.sellable });
            form.clearErrors();
        }
    }
    function submit(event: FormEvent) {
        event.preventDefault();
        form.put(`/clothing/${encodeURIComponent(set.kind)}/${set.id}`, {
            preserveScroll: true,
            onSuccess: () => setOpen(false),
        });
    }
    return (
        <Dialog open={open} onOpenChange={change}>
            <DialogTrigger
                render={
                    <Button className="max-sm:min-h-11" variant="outline" aria-label={`Edit ${id}`}>
                        <PencilIcon />
                        Edit
                    </Button>
                }
            />
            <DialogContent>
                <form onSubmit={submit} className="grid gap-4">
                    <DialogHeader>
                        <DialogTitle>Edit {id}</DialogTitle>
                        <DialogDescription>{set.libraries.join(', ') || 'Unmapped set'}</DialogDescription>
                    </DialogHeader>
                    <div className="grid gap-1.5">
                        <Label htmlFor="club">Minimum club level</Label>
                        <NativeSelect
                            className="max-sm:min-h-11"
                            id="club"
                            value={form.data.club}
                            onChange={(event) => form.setData('club', Number(event.target.value))}
                        >
                            <option value="0">Everyone</option>
                            <option value="1">Level 1</option>
                            <option value="2">Level 2</option>
                        </NativeSelect>
                    </div>
                    <Label className="min-h-10 font-normal">
                        <Checkbox
                            checked={form.data.selectable}
                            onCheckedChange={(v) => form.setData('selectable', v === true)}
                        />
                        Show in the outfit editor
                    </Label>
                    <Label className="min-h-10 font-normal">
                        <Checkbox
                            checked={form.data.sellable}
                            onCheckedChange={(v) => form.setData('sellable', v === true)}
                        />
                        Require players to own this set
                    </Label>
                    <FieldError message={form.errors.club ?? form.errors.sellable ?? form.errors.selectable} />
                    <DialogFooter>
                        <DialogClose render={<Button type="button" variant="outline" disabled={form.processing} />}>
                            Cancel
                        </DialogClose>
                        <Button disabled={form.processing} type="submit">
                            <PendingLabel pending={form.processing} idle="Save" busy="Saving" />
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}

function Activate({ item }: { item: Pending }) {
    const [open, setOpen] = useState(false);
    const form = useForm<{ library: string; metadata: File | null }>({ library: item.name, metadata: null });
    function submit(event: FormEvent) {
        event.preventDefault();
        form.post('/clothing/activation', {
            forceFormData: true,
            onSuccess: () => {
                form.reset();
                setOpen(false);
            },
        });
    }
    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                if (form.processing) return;
                form.reset();
                form.clearErrors();
                setOpen(next);
            }}
        >
            <DialogTrigger
                render={
                    <Button className="max-sm:min-h-11" variant="outline">
                        Add set data
                    </Button>
                }
            />
            <DialogContent className="sm:max-w-md">
                <form onSubmit={submit} className="grid min-w-0 gap-4">
                    <DialogHeader>
                        <DialogTitle>Activate clothing</DialogTitle>
                        <DialogDescription className="wrap-anywhere">
                            Use HabboAssets clothing info for {item.name}, revision {item.revision}. The figure map must
                            match the saved file.
                        </DialogDescription>
                    </DialogHeader>
                    <div className="grid min-w-0 gap-2">
                        <Label htmlFor="activation">Clothing metadata (.json, up to 256 KB)</Label>
                        <Input
                            type="file"
                            id="activation"
                            accept=".json"
                            onChange={(event) => form.setData('metadata', event.target.files?.[0] ?? null)}
                        />
                        <FieldError message={form.errors.metadata ?? form.errors.library} />
                    </div>
                    <DialogFooter>
                        <DialogClose render={<Button type="button" variant="outline" disabled={form.processing} />}>
                            Cancel
                        </DialogClose>
                        <Button type="submit" disabled={!form.data.metadata || form.processing}>
                            <PendingLabel pending={form.processing} idle="Activate" busy="Activating" />
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}

function Upload({ converter }: { converter: boolean }) {
    const [open, setOpen] = useState(false);
    const form = useForm<{ bundle: File | null; metadata: File | null; keep_pending: boolean }>({
        bundle: null,
        metadata: null,
        keep_pending: false,
    });
    function change(next: boolean) {
        if (form.processing) return;
        setOpen(next);
        if (!next) {
            form.reset();
            form.clearErrors();
        }
    }
    function submit(event: FormEvent) {
        event.preventDefault();
        form.post('/clothing', {
            forceFormData: true,
            onSuccess: () => {
                setOpen(false);
                form.reset();
            },
        });
    }
    return (
        <Dialog open={open} onOpenChange={change}>
            <DialogTrigger
                render={
                    <Button className="max-sm:min-h-11">
                        <UploadIcon />
                        Upload
                    </Button>
                }
            />
            <DialogContent className="sm:max-w-md">
                <form className="grid gap-4" onSubmit={submit}>
                    <DialogHeader>
                        <DialogTitle>Upload clothing</DialogTitle>
                        <DialogDescription>
                            Choose a new library and its matching figure data. Existing sets stay unchanged.
                        </DialogDescription>
                    </DialogHeader>
                    <div className="grid min-w-0 gap-2">
                        <Label htmlFor="bundle">Library ({converter ? '.hab or .nitro' : '.hab'}, up to 16 MB)</Label>
                        <Input
                            type="file"
                            id="bundle"
                            accept={converter ? '.hab,.nitro' : '.hab'}
                            onChange={(event) => form.setData('bundle', event.target.files?.[0] ?? null)}
                        />
                        <FieldError message={form.errors.bundle} />
                    </div>
                    <div className="grid min-w-0 gap-2">
                        <Label htmlFor="metadata">Clothing metadata (.json, up to 256 KB)</Label>
                        <Input
                            type="file"
                            id="metadata"
                            accept=".json"
                            onChange={(event) => form.setData('metadata', event.target.files?.[0] ?? null)}
                        />
                        <p className="text-xs text-muted-foreground">
                            Use the HabboAssets clothing info format with the library, revision, figure map and wearable
                            sets.
                        </p>
                        <FieldError message={form.errors.metadata} />
                    </div>
                    <Label className="min-h-10 font-normal">
                        <Checkbox
                            checked={form.data.keep_pending}
                            onCheckedChange={(v) => form.setData('keep_pending', v === true)}
                        />
                        Save the file even if set data is missing
                    </Label>
                    <DialogFooter>
                        <DialogClose render={<Button type="button" variant="outline" disabled={form.processing} />}>
                            Cancel
                        </DialogClose>
                        <Button type="submit" disabled={!form.data.bundle || !form.data.metadata || form.processing}>
                            <PendingLabel pending={form.processing} idle="Upload" busy="Uploading" />
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}

function libraryStatus(lib: Library) {
    if (lib.installed) return 'Installed';
    if (!lib.downloadable) return 'No bundle available';
    if (lib.revision === '%%REVISION%%')
        return lib.pending ? 'Saved · No published revision' : 'File only · No published revision';
    if (lib.pending) return lib.wearable ? 'Saved · Check for matching set data' : 'Saved · Awaiting set data';
    return lib.wearable ? `Revision ${lib.revision}` : 'File only · Set data pending';
}

function Sync({ libraries, manage }: { libraries: Library[]; manage: boolean }) {
    const [open, setOpen] = useState(false);
    const form = useForm<{ libraries: string[] }>({ libraries: [] });
    const selected = form.data.libraries;
    const available = libraries.filter((lib) => lib.downloadable && !lib.installed && (!lib.pending || lib.wearable));
    const unsaved = available.filter((lib) => !lib.pending);
    function key(lib: Library) {
        return `${lib.name}:${lib.revision}`;
    }
    function select(id: string, checked: boolean) {
        form.clearErrors();
        form.setData('libraries', checked ? [...selected, id] : selected.filter((v) => v !== id));
    }
    function submit(event: FormEvent) {
        event.preventDefault();
        form.post('/clothing/sync', {
            onSuccess: () => {
                form.reset();
                setOpen(false);
            },
        });
    }
    return (
        <>
            {manage && (
                <div className="sticky top-2 z-10 flex flex-wrap items-center justify-between gap-2 rounded-xl border bg-card p-3 shadow-xs">
                    <Button
                        className="max-sm:min-h-11"
                        variant="outline"
                        disabled={!selected.length && !unsaved.length}
                        onClick={() => form.setData('libraries', selected.length ? [] : unsaved.slice(0, 12).map(key))}
                    >
                        {selected.length
                            ? 'Clear selection'
                            : unsaved.length > 12
                              ? 'Select first 12'
                              : 'Select available'}
                    </Button>
                    <Dialog
                        open={open}
                        onOpenChange={(next) => {
                            if (!form.processing) setOpen(next);
                        }}
                    >
                        <DialogTrigger
                            render={
                                <Button className="max-sm:min-h-11" disabled={selected.length === 0}>
                                    Review sync ({selected.length})
                                </Button>
                            }
                        />
                        <DialogContent className="sm:max-w-md">
                            <form className="grid gap-4" onSubmit={submit}>
                                <DialogHeader>
                                    <DialogTitle>Import selected clothing?</DialogTitle>
                                    <DialogDescription>
                                        Sets keep their club and ownership rules. Files without a figure map or set data
                                        stay under Awaiting set data. A conflict stops the whole batch.
                                    </DialogDescription>
                                </DialogHeader>
                                <ul className="grid max-h-[45dvh] gap-2 overflow-auto text-sm wrap-anywhere">
                                    {libraries
                                        .filter((lib) => selected.includes(key(lib)))
                                        .map((lib) => (
                                            <li key={lib.name}>
                                                {lib.name}{' '}
                                                <span className="text-muted-foreground">
                                                    {lib.wearable ? `v${lib.revision}` : 'File only'}
                                                </span>
                                            </li>
                                        ))}
                                </ul>
                                <FieldError message={form.errors.libraries} />
                                <DialogFooter>
                                    <DialogClose
                                        render={<Button type="button" variant="outline" disabled={form.processing} />}
                                    >
                                        Cancel
                                    </DialogClose>
                                    <Button type="submit" disabled={form.processing || selected.length === 0}>
                                        <PendingLabel pending={form.processing} idle="Sync clothing" busy="Syncing" />
                                    </Button>
                                </DialogFooter>
                            </form>
                        </DialogContent>
                    </Dialog>
                </div>
            )}
            <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
                {libraries.map((lib) => {
                    const id = key(lib);
                    const checked = selected.includes(id);
                    const enabled = manage && available.includes(lib);
                    return (
                        <div
                            key={id}
                            className="flex items-center gap-3 rounded-xl border bg-card p-3 font-normal shadow-xs has-checked:border-primary has-checked:bg-primary/5"
                        >
                            {import.meta.env.MODE === 'demo' ? (
                                <DemoPreview name={lib.name} className="size-16" />
                            ) : (
                                <AssetPreview
                                    name={lib.name}
                                    thumbnail={lib.preview}
                                    fullSize={`https://www.habboassets.com/imaging/clothing/${encodeURIComponent(lib.name)}.png?revision=${encodeURIComponent(lib.revision)}`}
                                    className="size-16"
                                />
                            )}
                            <Label className="min-w-0 flex-1 gap-3 font-normal leading-normal">
                                <span className="grid min-w-0 flex-1 gap-1.5">
                                    <span className="font-medium wrap-anywhere">{lib.name}</span>
                                    <span className="text-xs text-muted-foreground">{libraryStatus(lib)}</span>
                                </span>
                                {enabled && (
                                    <Checkbox
                                        checked={checked}
                                        disabled={!checked && selected.length >= 12}
                                        onCheckedChange={(value) => select(id, value === true)}
                                    />
                                )}
                            </Label>
                        </div>
                    );
                })}
            </div>
        </>
    );
}
