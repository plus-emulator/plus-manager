import { demoImage } from '@/demo/images';
import { DemoPreview } from '@/demo/preview';
import { Link, router } from '@inertiajs/react';
import { ChevronRightIcon, DownloadIcon, FileIcon, FolderIcon, SearchIcon, Trash2Icon, UploadIcon } from 'lucide-react';
import { useEffect, useState, type FormEvent } from 'react';

import { AssetPreview, FurniturePreview } from '@/components/asset-preview';
import { ConfirmDialog } from '@/components/confirm-dialog';
import { PageHeader } from '@/components/page-header';
import { PendingLabel } from '@/components/pending-label';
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
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { useCan } from '@/hooks/use-can';
import { formatBytes, formatUnixTime } from '@/lib/format';
import type { AssetEntry, AssetListing, AssetRoot } from '@/types';

type GameFolder = { kind: 'furniture'; icons: { root: string; path: string } | null } | { kind: 'clothing' } | null;

type Props = {
    game_folder: GameFolder;
    root: AssetRoot;
    roots: AssetRoot[];
    path: string;
    search: string | null;
    entries: AssetListing;
    max_upload_mb: number;
};

function browseUrl(root: AssetRoot, path: string, search?: string | null, page?: number) {
    const query = new URLSearchParams();
    if (path) query.set('path', path);
    if (search) query.set('search', search);
    if (page && page > 1) query.set('page', String(page));
    const text = query.toString();

    return `/assets/${root.key}${text ? `?${text}` : ''}`;
}

function fileUrl(root: string, path: string) {
    if (import.meta.env.MODE === 'demo') return demoImage(path.replace(/\.png$/, ''));
    return `/assets/${root}/file?path=${encodeURIComponent(path)}`;
}

export default function Show({ root, roots, path, search, entries, max_upload_mb, game_folder }: Props) {
    const can = useCan();
    const parts = path === '' ? [] : path.split('/');

    return (
        <>
            <PageHeader
                title={root.label}
                description="Folders first, then files by name. Select a thumbnail to view the full image."
                actions={
                    import.meta.env.MODE !== 'demo' &&
                    can('assets.manage') && <UploadDialog root={root} path={path} maxMb={max_upload_mb} />
                }
            />
            <div className="grid gap-4">
                {roots.length > 1 && (
                    <nav aria-label="Asset folders" className="flex flex-wrap gap-1">
                        {roots.map((other) => (
                            <Button
                                key={other.key}
                                variant={other.key === root.key ? 'secondary' : 'ghost'}
                                size="sm"
                                nativeButton={false}
                                render={<Link href={`/assets/${other.key}`} />}
                                aria-current={other.key === root.key ? 'page' : undefined}
                            >
                                {other.label}
                            </Button>
                        ))}
                    </nav>
                )}

                <div className="flex flex-wrap items-center justify-between gap-3">
                    <nav aria-label="Folder path" className="flex min-w-0 flex-wrap items-center gap-1 text-sm">
                        <Link href={browseUrl(root, '')} className="font-medium hover:underline">
                            {root.label}
                        </Link>
                        {parts.map((part, index) => {
                            const target = parts.slice(0, index + 1).join('/');
                            const last = index === parts.length - 1;

                            return (
                                <span key={target} className="flex items-center gap-1">
                                    <ChevronRightIcon className="size-3.5 text-muted-foreground" />
                                    {last ? (
                                        <span className="font-medium" aria-current="page">
                                            {part}
                                        </span>
                                    ) : (
                                        <Link href={browseUrl(root, target)} className="hover:underline">
                                            {part}
                                        </Link>
                                    )}
                                </span>
                            );
                        })}
                    </nav>
                    <FolderSearch key={browseUrl(root, path)} root={root} path={path} search={search} />
                </div>

                {entries.data.length === 0 ? (
                    <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                        {search ? `Nothing in this folder matches "${search}".` : 'This folder is empty.'}
                    </section>
                ) : (
                    <div className="rounded-xl border bg-card shadow-xs">
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead className="w-14">
                                        <span className="sr-only">Preview</span>
                                    </TableHead>
                                    <TableHead>Name</TableHead>
                                    <TableHead className="text-right">Size</TableHead>
                                    <TableHead>Changed</TableHead>
                                    <TableHead className="text-right">
                                        <span className="sr-only">Actions</span>
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {entries.data.map((entry) => (
                                    <EntryRow
                                        key={entry.path}
                                        root={root}
                                        entry={entry}
                                        gameFolder={game_folder}
                                        manage={can('assets.manage')}
                                    />
                                ))}
                            </TableBody>
                        </Table>
                    </div>
                )}

                {entries.last_page > 1 && (
                    <nav
                        aria-label="Pages"
                        className="flex items-center justify-between gap-4 text-sm text-muted-foreground"
                    >
                        <span className="tabular-nums">
                            {(entries.page - 1) * entries.per_page + 1} to{' '}
                            {Math.min(entries.page * entries.per_page, entries.total)} of {entries.total}
                        </span>
                        <div className="flex gap-2">
                            <PageLink
                                href={browseUrl(root, path, search, entries.page - 1)}
                                disabled={entries.page <= 1}
                                label="Previous"
                            />
                            <PageLink
                                href={browseUrl(root, path, search, entries.page + 1)}
                                disabled={entries.page >= entries.last_page}
                                label="Next"
                            />
                        </div>
                    </nav>
                )}
            </div>
        </>
    );
}

function PageLink({ href, disabled, label }: { href: string; disabled: boolean; label: string }) {
    if (disabled) {
        return (
            <Button variant="outline" size="sm" disabled>
                {label}
            </Button>
        );
    }

    return (
        <Button variant="outline" size="sm" nativeButton={false} render={<Link href={href} preserveScroll={false} />}>
            {label}
        </Button>
    );
}

type FileProps = { root: AssetRoot; entry: AssetEntry; gameFolder: GameFolder };

function FilePreview({ root, entry, gameFolder }: FileProps) {
    if (entry.preview)
        return <AssetPreview name={entry.name} fullSize={fileUrl(root.key, entry.path)} className="size-10" />;

    const name = entry.name.match(/^([a-z0-9_-]+)\.(?:hab|nitro)$/i)?.[1];
    if (!name || !gameFolder) return <FileIcon className="size-5 text-muted-foreground" />;
    if (gameFolder.kind === 'clothing') {
        return (
            <AssetPreview
                name={name}
                fullSize={`https://www.habboassets.com/imaging/clothing/${name}.png`}
                className="size-10"
                renderOnOpen
            />
        );
    }

    const { icons } = gameFolder;
    const icon = icons && fileUrl(icons.root, [icons.path, `${name}_icon.png`].filter(Boolean).join('/'));
    return <FurniturePreview name={name} icon={icon} className="size-10" />;
}

function EntryRow({ root, entry, manage, gameFolder }: FileProps & { manage: boolean }) {
    const folder = entry.kind === 'folder';

    return (
        <TableRow>
            <TableCell>
                <span className="flex size-10 items-center justify-center rounded-md bg-muted/60">
                    {folder ? (
                        <FolderIcon className="size-5 text-muted-foreground" />
                    ) : import.meta.env.MODE === 'demo' ? (
                        <DemoPreview name={entry.name.replace(/(?:_icon)?\.png$/, '')} className="size-10" />
                    ) : (
                        <FilePreview root={root} entry={entry} gameFolder={gameFolder} />
                    )}
                </span>
            </TableCell>
            <TableCell className="w-full max-w-0 truncate font-medium">
                {folder ? (
                    <Link href={browseUrl(root, entry.path)} className="hover:underline">
                        {entry.name}
                    </Link>
                ) : (
                    <span title={entry.name}>{entry.name}</span>
                )}
            </TableCell>
            <TableCell className="text-right text-muted-foreground tabular-nums">
                {entry.size === null ? '-' : formatBytes(entry.size)}
            </TableCell>
            <TableCell className="text-muted-foreground tabular-nums">
                {entry.modified === null ? '-' : formatUnixTime(entry.modified)}
            </TableCell>
            <TableCell className="text-right">
                {!folder && (
                    <div className="-mr-2 flex justify-end gap-1">
                        <Button
                            variant="ghost"
                            size="icon"
                            nativeButton={false}
                            render={<a href={fileUrl(root.key, entry.path)} download={entry.name} />}
                            aria-label={`Download ${entry.name}`}
                        >
                            <DownloadIcon />
                        </Button>
                        {manage && (
                            <ConfirmDialog
                                trigger={
                                    <Button variant="ghost" size="icon" aria-label={`Delete ${entry.name}`}>
                                        <Trash2Icon />
                                    </Button>
                                }
                                title={`Delete ${entry.name}?`}
                                description="The file is removed from the server. Players who still need it see a missing image or item."
                                confirmLabel="Delete file"
                                onConfirm={() =>
                                    router.delete(`/assets/${root.key}/files`, {
                                        data: { path: entry.path },
                                        preserveScroll: true,
                                    })
                                }
                            />
                        )}
                    </div>
                )}
            </TableCell>
        </TableRow>
    );
}

function UploadDialog({ root, path, maxMb }: { root: AssetRoot; path: string; maxMb: number }) {
    const [open, setOpen] = useState(false);
    const [files, setFiles] = useState<File[]>([]);
    const [overwrite, setOverwrite] = useState(false);
    const [uploading, setUploading] = useState(false);
    const [progress, setProgress] = useState<number | null>(null);

    function changeOpen(next: boolean) {
        setOpen(next);
        if (!next) {
            setFiles([]);
            setOverwrite(false);
        }
    }

    function submit(event: FormEvent) {
        event.preventDefault();
        const data = new FormData();
        data.set('path', path);
        if (overwrite) data.set('overwrite', '1');
        for (const file of files) data.append('files[]', file);

        router.post(`/assets/${root.key}/files`, data, {
            preserveScroll: true,
            onStart: () => setUploading(true),
            onProgress: (event) => setProgress(event?.percentage ?? null),
            onFinish: () => {
                setUploading(false);
                setProgress(null);
            },
            onSuccess: (page) => {
                if (!page.props.error) {
                    changeOpen(false);
                }
            },
        });
    }

    return (
        <Dialog open={open} onOpenChange={changeOpen}>
            <DialogTrigger
                render={
                    <Button>
                        <UploadIcon />
                        Upload
                    </Button>
                }
            />
            <DialogContent className="sm:max-w-md">
                <form onSubmit={submit} className="grid gap-4" noValidate>
                    <DialogHeader>
                        <DialogTitle>Upload files</DialogTitle>
                        <DialogDescription>
                            Into {root.label}
                            {path ? ` / ${path}` : ''}. Images, sounds, JSON, XML, text and .nitro files up to {maxMb}{' '}
                            MB each.
                        </DialogDescription>
                    </DialogHeader>
                    <div className="grid content-start gap-1.5">
                        <Label htmlFor="upload-files">Files</Label>
                        <Input
                            id="upload-files"
                            type="file"
                            multiple
                            onChange={(event) => setFiles([...(event.target.files ?? [])])}
                        />
                        {files.length > 0 && (
                            <p className="text-xs text-muted-foreground tabular-nums">
                                {files.length === 1 ? '1 file' : `${files.length} files`},{' '}
                                {formatBytes(files.reduce((total, file) => total + file.size, 0))}
                            </p>
                        )}
                    </div>
                    <label className="flex items-center gap-2 text-sm">
                        <Checkbox checked={overwrite} onCheckedChange={(checked) => setOverwrite(checked === true)} />
                        Replace files that already exist
                    </label>
                    {progress !== null && (
                        <div className="h-1.5 overflow-hidden rounded-full bg-muted">
                            <div className="h-full bg-primary transition-[width]" style={{ width: `${progress}%` }} />
                        </div>
                    )}
                    <DialogFooter>
                        <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
                        <Button type="submit" disabled={files.length === 0 || uploading}>
                            <PendingLabel pending={uploading} idle="Upload" busy="Uploading" />
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}

function FolderSearch({ root, path, search }: Pick<Props, 'root' | 'path' | 'search'>) {
    const [query, setQuery] = useState(search ?? '');
    const url = browseUrl(root, path, query);

    useEffect(() => {
        if (query === (search ?? '')) return;
        const timer = setTimeout(() => {
            router.get(url, {}, { preserveState: true, preserveScroll: true, replace: true });
        }, 300);

        return () => clearTimeout(timer);
    }, [query, search, url]);

    return (
        <div className="relative w-full sm:w-64">
            <SearchIcon className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input
                type="search"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder="Search this folder"
                aria-label="Search this folder"
                className="pl-8"
            />
        </div>
    );
}
