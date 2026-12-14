import { ChevronRightIcon, EyeOffIcon, FolderRootIcon, GripVerticalIcon, PlusIcon, SearchIcon } from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type DragEvent, type KeyboardEvent } from 'react';
import { cn } from 'cn';

import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';

import { PageIcon } from './Icons';
import type { Page } from './types';

type Props = {
    pages: Page[];
    selected: number | null;
    manage: boolean;
    busy: boolean;
    onSelect: (id: number) => void;
    onMove: (page: Page, parent: number | null, before: number | null) => void;
    onDropOffers: (target: Page) => void;
    onCreate: (parent: number | null) => void;
};

type Drop = { kind: 'root'; target: null } | { kind: 'inside' | 'before' | 'after' | 'offers'; target: Page };

function pageIndex(pages: Page[]) {
    const byId = new Map(pages.map((page) => [page.id, page]));
    const children = new Map<number | null, Page[]>();
    for (const page of pages) {
        const parent = page.parent_id !== null && byId.has(page.parent_id) ? page.parent_id : null;
        const siblings = children.get(parent) ?? [];
        siblings.push(page);
        children.set(parent, siblings);
    }

    function path(id: number | null) {
        const ids = new Set<number>();
        while (id !== null && byId.has(id) && !ids.has(id)) {
            ids.add(id);
            id = byId.get(id)?.parent_id ?? null;
        }
        return ids;
    }

    return { children, path };
}

function visibleRows(pages: Page[], tree: ReturnType<typeof pageIndex>, open: Set<number>, query: string) {
    const matches = new Set<number>();
    if (query) {
        for (const page of pages) {
            if (page.caption.toLowerCase().includes(query) || String(page.id) === query) {
                for (const id of tree.path(page.id)) matches.add(id);
            }
        }
    }

    const rows: { page: Page; level: number; expanded?: boolean; index: number; size: number }[] = [];
    function add(parent: number | null, level: number) {
        const all = tree.children.get(parent) ?? [];
        const siblings = query ? all.filter((page) => matches.has(page.id)) : all;
        siblings.forEach((page, index) => {
            const branch = tree.children.get(page.id)?.some((child) => !query || matches.has(child.id));
            const expanded = branch ? Boolean(query) || open.has(page.id) : undefined;
            rows.push({ page, level, expanded, index, size: siblings.length });
            if (expanded) add(page.id, level + 1);
        });
    }
    add(null, 1);
    return rows;
}

export function PageTree({ pages, selected, manage, busy, onSelect, onMove, onDropOffers, onCreate }: Props) {
    const tree = useMemo(() => pageIndex(pages), [pages]);
    const [open, setOpen] = useState(() => tree.path(selected));
    const [search, setSearch] = useState('');
    const [focus, setFocus] = useState(selected);
    const [dragged, setDragged] = useState<Page | null>(null);
    const [drop, setDrop] = useState<Drop | null>(null);
    const [edge, setEdge] = useState(0);
    const list = useRef<HTMLDivElement>(null);
    const query = search.trim().toLowerCase();
    const rows = useMemo(() => visibleRows(pages, tree, open, query), [pages, tree, open, query]);
    const current =
        rows.find((row) => row.page.id === focus) ?? rows.find((row) => row.page.id === selected) ?? rows[0];

    useEffect(() => {
        setFocus(selected);
        setOpen((previous) => new Set([...previous, ...tree.path(selected)]));
    }, [selected, tree]);

    useEffect(() => {
        const container = list.current;
        if (!container) return;
        if (query) {
            container.scrollTop = 0;
            return;
        }
        const frame = requestAnimationFrame(() => {
            const row = document.getElementById('catalogue-page-' + selected);
            if (!row) return;
            const bounds = container.getBoundingClientRect();
            const { top, bottom } = row.getBoundingClientRect();
            if (top < bounds.top) container.scrollTop += top - bounds.top;
            else if (bottom > bounds.bottom) container.scrollTop += bottom - bounds.bottom;
        });
        return () => cancelAnimationFrame(frame);
    }, [selected, tree, query]);

    useEffect(() => {
        if (!edge) return;
        const timer = window.setInterval(() => list.current?.scrollBy(0, edge * 5), 20);
        return () => clearInterval(timer);
    }, [edge]);

    useEffect(() => {
        window.addEventListener('dragend', stop);
        window.addEventListener('drop', stop);
        return () => {
            window.removeEventListener('dragend', stop);
            window.removeEventListener('drop', stop);
        };
    }, []);

    useEffect(() => {
        if (drop?.kind !== 'inside' && drop?.kind !== 'offers') return;
        const id = drop.target.id;
        if (open.has(id) || !tree.children.has(id) || query) return;
        const timer = window.setTimeout(() => setOpen((previous) => new Set(previous).add(id)), 540);
        return () => clearTimeout(timer);
    }, [drop, open, query, tree]);

    function toggle(id: number) {
        setOpen((previous) => {
            const next = new Set(previous);
            if (!next.delete(id)) next.add(id);
            return next;
        });
    }

    function select(page: Page) {
        if (busy) return;
        setFocus(page.id);
        if (tree.children.has(page.id) && !query && (page.id === selected || !open.has(page.id))) toggle(page.id);
        if (page.id !== selected) onSelect(page.id);
    }

    function navigate(event: KeyboardEvent) {
        if (!current) return;
        const { page, expanded } = current;
        const index = rows.indexOf(current);
        let next = page.id;
        switch (event.key) {
            case 'Home':
                next = rows[0].page.id;
                break;
            case 'End':
                next = rows[rows.length - 1].page.id;
                break;
            case 'ArrowUp':
                next = rows[index - 1]?.page.id ?? next;
                break;
            case 'ArrowDown':
                next = rows[index + 1]?.page.id ?? next;
                break;
            case 'ArrowLeft':
                if (expanded && !query) toggle(page.id);
                else next = page.parent_id ?? next;
                break;
            case 'ArrowRight':
                if (expanded) next = rows[index + 1].page.id;
                else if (expanded === false) toggle(page.id);
                break;
            case ' ':
            case 'Enter':
                select(page);
                break;
            default:
                return;
        }
        event.preventDefault();
        setFocus(next);
        document.getElementById('catalogue-page-' + next)?.scrollIntoView({ block: 'nearest' });
    }

    function destination(event: DragEvent, target: Page | null): Drop | null {
        if (!manage || busy) return null;
        if (!dragged) {
            if (!target || target.id === selected || !event.dataTransfer.types.includes('application/x-plus-offers'))
                return null;
            return { kind: 'offers', target };
        }
        const rect = event.currentTarget.getBoundingClientRect();
        if (!target || (dragged.parent_id !== null && event.clientX - rect.left < 24))
            return { kind: 'root', target: null };
        if (tree.path(target.id).has(dragged.id)) return null;
        const y = (event.clientY - rect.top) / rect.height;
        const kind = y < 0.25 ? 'before' : y > 0.75 ? 'after' : 'inside';
        return { kind, target };
    }

    function hover(event: DragEvent, target: Page | null) {
        const next = destination(event, target);
        if (next) {
            event.preventDefault();
            event.dataTransfer.dropEffect = 'move';
        }
        if (next?.kind !== drop?.kind || next?.target?.id !== drop?.target?.id) setDrop(next);
    }

    function stop() {
        setDrop(null);
        setDragged(null);
        setEdge(0);
    }

    function place(event: DragEvent, target: Page | null) {
        event.preventDefault();
        const dest = destination(event, target);
        stop();
        if (!dest) return;
        if (dest.kind === 'offers') return onDropOffers(dest.target);
        if (!dragged) return;
        let parent: number | null = null;
        let before: number | null = null;
        if (dest.kind === 'inside') {
            parent = dest.target.id;
            setOpen((previous) => new Set(previous).add(dest.target.id));
        } else if (dest.kind !== 'root') {
            parent = dest.target.parent_id;
            const siblings = tree.children.get(parent) ?? [];
            const index = siblings.findIndex((p) => p.id === dest.target.id);
            before = dest.kind === 'before' ? dest.target.id : (siblings[index + 1]?.id ?? null);
        }
        if (before === dragged.id) return;
        if (parent === dragged.parent_id) {
            const siblings = tree.children.get(parent) ?? [];
            const index = siblings.findIndex((p) => p.id === dragged.id);
            if (before === (siblings[index + 1]?.id ?? null)) return;
        }
        onMove(dragged, parent, before);
    }

    return (
        <section
            aria-label="Catalogue pages"
            className="lg:sticky lg:top-3 flex min-w-0 flex-col overflow-hidden rounded-xl border bg-card text-sm shadow-xs"
        >
            <div className="grid gap-3 p-3">
                <div className="flex items-center justify-between gap-2 pl-1">
                    <h2 className="font-semibold">
                        Pages{' '}
                        <span className="ml-1 font-normal text-muted-foreground tabular-nums">{pages.length}</span>
                    </h2>
                    {manage && (
                        <Button
                            variant="outline"
                            size="sm"
                            className="pointer-coarse:h-11"
                            disabled={busy}
                            onClick={() => onCreate(null)}
                        >
                            <PlusIcon />
                            New page
                        </Button>
                    )}
                </div>
                <div className="relative">
                    <SearchIcon
                        aria-hidden
                        className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
                    />
                    <Input
                        type="search"
                        className="pl-8 pointer-coarse:h-11"
                        aria-label="Search pages"
                        placeholder="Search pages"
                        value={search}
                        onChange={(event) => setSearch(event.target.value)}
                        onKeyDown={(event) => {
                            if (event.key === 'ArrowDown' && rows.length) {
                                event.preventDefault();
                                setFocus(rows[0].page.id);
                                list.current?.focus();
                                if (list.current) list.current.scrollTop = 0;
                            }
                        }}
                    />
                </div>
            </div>
            {manage && (
                <div
                    onDragOver={(event) => hover(event, null)}
                    onDragLeave={() => setDrop(null)}
                    onDrop={(event) => place(event, null)}
                    className={cn(
                        'flex min-h-9 items-center gap-2 border-y bg-muted/40 px-4 text-xs text-muted-foreground',
                        dragged && 'border-dashed border-primary text-primary',
                        drop?.kind === 'root' && 'bg-primary/15 font-medium',
                    )}
                >
                    <FolderRootIcon aria-hidden className="pointer-events-none size-4" />
                    {dragged ? 'Drop here for top level' : 'Drag to the left edge for top level'}
                </div>
            )}
            <div className="relative min-h-0 flex-1">
                <div
                    ref={list}
                    role="tree"
                    tabIndex={0}
                    aria-label="Pages"
                    aria-activedescendant={current && 'catalogue-page-' + current.page.id}
                    className="group/tree max-h-[35dvh] overflow-auto overscroll-contain p-1.5 outline-none lg:max-h-[65dvh]"
                    onKeyDown={navigate}
                    onDrop={(event) => {
                        if (
                            event.target === event.currentTarget &&
                            dragged &&
                            event.clientX - event.currentTarget.getBoundingClientRect().left < 30
                        )
                            place(event, null);
                    }}
                    onDragOver={(event) => {
                        if (
                            !manage ||
                            busy ||
                            (!dragged && !event.dataTransfer.types.includes('application/x-plus-offers'))
                        )
                            return;
                        const { top, bottom, left } = event.currentTarget.getBoundingClientRect();
                        if (event.target === event.currentTarget) {
                            if (dragged && event.clientX - left < 30) hover(event, null);
                            else setDrop(null);
                        }
                        setEdge(event.clientY < top + 32 ? -1 : event.clientY > bottom - 32 ? 1 : 0);
                    }}
                    onDragLeave={(event) => {
                        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
                            setDrop(null);
                            setEdge(0);
                        }
                    }}
                >
                    {rows.map(({ page, level, expanded, index, size }) => {
                        const active = page.id === selected;
                        const spot = drop?.target?.id === page.id ? drop.kind : null;
                        const indent = Math.min(level - 1, 6) * 16;
                        return (
                            <div
                                key={page.id}
                                id={'catalogue-page-' + page.id}
                                role="treeitem"
                                aria-selected={active}
                                aria-expanded={expanded}
                                aria-level={level}
                                aria-posinset={index + 1}
                                aria-setsize={size}
                                title={page.caption + ' (#' + page.id + ')'}
                                draggable={manage && !busy}
                                onDragStart={(event) => {
                                    if (!manage || busy) {
                                        event.preventDefault();
                                        return;
                                    }
                                    event.dataTransfer.setData('application/x-plus-page', String(page.id));
                                    event.dataTransfer.effectAllowed = 'move';
                                    setDragged(page);
                                }}
                                onDragOver={(event) => hover(event, page)}
                                onDrop={(event) => place(event, page)}
                                onClick={(event) => {
                                    list.current?.focus({ preventScroll: true });
                                    if (
                                        (event.target as Element).closest('[data-expand]') &&
                                        expanded !== undefined &&
                                        !query
                                    ) {
                                        setFocus(page.id);
                                        toggle(page.id);
                                    } else select(page);
                                }}
                                style={{ paddingLeft: indent }}
                                className={cn(
                                    'group relative flex h-9 cursor-pointer items-center gap-1.5 rounded-md pr-2 select-none active:scale-[.99] pointer-coarse:h-11',
                                    current?.page.id === page.id &&
                                        'group-focus-visible/tree:ring-2 group-focus-visible/tree:ring-ring group-focus-visible/tree:ring-inset',
                                    active ? 'bg-primary/10 font-medium text-primary' : 'hover:bg-muted',
                                    dragged?.id === page.id && 'opacity-45',
                                    (spot === 'inside' || spot === 'offers') &&
                                        'bg-primary/15 text-primary ring-2 ring-primary ring-inset',
                                )}
                            >
                                {level > 1 && (
                                    <span className="absolute inset-y-0 w-px bg-border" style={{ left: indent - 4 }} />
                                )}
                                <span
                                    data-expand
                                    className="flex h-full w-5 shrink-0 items-center justify-center pointer-coarse:w-11"
                                >
                                    {expanded !== undefined && (
                                        <ChevronRightIcon
                                            aria-hidden
                                            className={cn(
                                                'size-3.5 text-muted-foreground group-focus-visible/tree:transition-none motion-safe:transition-transform motion-safe:duration-150 motion-safe:ease-out',
                                                expanded && 'rotate-90',
                                            )}
                                        />
                                    )}
                                </span>
                                <PageIcon icon={page.icon} />
                                <span className="min-w-0 flex-1 truncate">{page.caption}</span>
                                {spot === 'inside' || spot === 'offers' ? (
                                    <span className="text-xs font-medium">
                                        {spot === 'inside' ? 'Nest' : 'Move here'}
                                    </span>
                                ) : (
                                    <>
                                        {!page.visible && (
                                            <EyeOffIcon
                                                className="size-3.5 shrink-0 text-muted-foreground"
                                                aria-label="Hidden"
                                            />
                                        )}
                                        {!page.enabled && <span className="text-xs text-muted-foreground">Off</span>}
                                        {page.offer_count > 0 && (
                                            <span className="text-xs text-muted-foreground tabular-nums">
                                                {page.offer_count}
                                            </span>
                                        )}
                                        {manage && (
                                            <GripVerticalIcon
                                                aria-hidden
                                                className="size-3.5 shrink-0 cursor-grab text-muted-foreground opacity-0 group-hover:opacity-100 pointer-coarse:hidden"
                                            />
                                        )}
                                    </>
                                )}
                                {(spot === 'before' || spot === 'after') && (
                                    <span
                                        style={{ left: indent + 5 }}
                                        className={cn(
                                            'pointer-events-none absolute right-0 z-10 h-0.5 rounded-full bg-primary before:absolute before:-top-0.5 before:size-1.5 before:rounded-full before:bg-primary',
                                            spot === 'before' ? '-top-px' : '-bottom-px',
                                        )}
                                    />
                                )}
                            </div>
                        );
                    })}
                </div>
                {dragged && dragged.parent_id !== null && (
                    <span
                        aria-hidden
                        className={cn(
                            'pointer-events-none absolute inset-y-1 left-0 w-1 rounded-r-full bg-primary/30',
                            drop?.kind === 'root' && 'bg-primary',
                        )}
                    />
                )}
                {!rows.length && (
                    <p role="status" className="px-4 pb-6 text-muted-foreground">
                        {query ? 'No matching pages.' : 'No pages yet.'}
                    </p>
                )}
            </div>
        </section>
    );
}
