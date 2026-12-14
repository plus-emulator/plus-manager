import { ChevronRightIcon, EyeOffIcon, FolderRootIcon, GripVerticalIcon, PlusIcon, SearchIcon } from 'lucide-react';
import {
    createContext,
    useContext,
    useEffect,
    useMemo,
    useRef,
    useState,
    type DragEvent,
    type KeyboardEvent,
    type ReactNode,
    type ReactElement,
} from 'react';
import { cn } from 'cn';

import { PageHeader } from '@/components/page-header';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';

import { openCatalogueMenu } from './CatalogueMenu';
import { PageIcon } from './Icons';
import type { Page } from './types';

export type PageMenu = (item: Page, trigger: ReactElement) => ReactElement;
type Props = {
    tree: ReturnType<typeof pageIndex>;
    menu: PageMenu;
    pages: Page[];
    selected: number | null;
    tab: Page | undefined;
    children: ReactNode;
    manage: boolean;
    busy: boolean;
    onSelect: (id: number) => void;
    onMove: (page: Page, parent: number | null, before: number | null) => void;
    onDropOffers: (target: Page) => void;
    onCreate: (parent: number | null) => void;
};

type Drop = { kind: 'root'; target: null } | { kind: 'inside' | 'before' | 'after' | 'offers'; target: Page };

type Surface = 'section' | 'group' | 'card' | 'folder';
const PageDrag = createContext<(page: Page, surface: Surface, style: string) => React.HTMLAttributes<HTMLElement>>(
    (_, __, className) => ({ className }),
);

export function usePageDrag() {
    return useContext(PageDrag);
}

export function pageIndex(pages: Page[]) {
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

function visibleRows(
    pages: Page[],
    tree: ReturnType<typeof pageIndex>,
    collapsed: Set<number>,
    query: string,
    root: number | null,
) {
    const matches = new Set<number>();
    if (query) {
        for (const page of pages) {
            if (page.caption.toLowerCase().includes(query) || String(page.id) === query) {
                for (const id of tree.path(page.id)) matches.add(id);
            }
        }
    }

    const seen = new Set<number>(root === null ? [] : [root]);
    const rows: { page: Page; level: number; expanded?: boolean; index: number; size: number }[] = [];
    function add(parent: number | null, level: number) {
        const all = tree.children.get(parent) ?? [];
        const siblings = query ? all.filter((page) => matches.has(page.id)) : all;
        siblings.forEach((page, index) => {
            if (seen.has(page.id)) return;
            seen.add(page.id);
            const branch = tree.children.get(page.id)?.some((child) => !query || matches.has(child.id));
            const expanded = branch ? Boolean(query) || !collapsed.has(page.id) : undefined;
            rows.push({ page, level, expanded, index, size: siblings.length });
            if (expanded) add(page.id, level + 1);
        });
    }
    add(root, 1);
    return rows;
}

export function PageTree({
    menu,
    tree,
    pages,
    tab,
    children,
    selected,
    manage,
    busy,
    onSelect,
    onMove,
    onDropOffers,
    onCreate,
}: Props) {
    const [collapsed, setCollapsed] = useState(new Set<number>());
    const [globalSearch, setGlobalSearch] = useState(false);
    const tabs = useRef<HTMLElement>(null);
    const roots = tree.children.get(null) ?? [];
    const hasPages = !!tab && tree.children.has(tab.id);
    const [search, setSearch] = useState('');
    const [focus, setFocus] = useState(selected);
    const [dragged, setDragged] = useState<Page | null>(null);
    const [drop, setDrop] = useState<Drop | null>(null);
    const [edge, setEdge] = useState(0);
    const list = useRef<HTMLDivElement>(null);
    const query = search.trim().toLowerCase();
    const allSections = Boolean(query) && (globalSearch || !hasPages);
    const root = allSections ? null : (tab?.id ?? null);
    const showTree = hasPages || allSections;
    const rows = useMemo(() => visibleRows(pages, tree, collapsed, query, root), [pages, tree, collapsed, query, root]);
    useEffect(() => {
        setSearch('');
        setGlobalSearch(false);
        setCollapsed(new Set());
        const bar = tabs.current;
        const active = bar?.querySelector('[aria-current]');
        if (!bar || !active) return;
        const { left, right } = active.getBoundingClientRect();
        const bounds = bar.getBoundingClientRect();
        if (left < bounds.left) bar.scrollLeft += left - bounds.left - 6;
        else if (right > bounds.right) bar.scrollLeft += right - bounds.right + 6;
    }, [tab?.id]);
    const current =
        rows.find((row) => row.page.id === focus) ?? rows.find((row) => row.page.id === selected) ?? rows[0];

    useEffect(() => {
        setFocus(selected);
        setCollapsed((previous) => {
            const next = new Set(previous);
            for (const id of tree.path(selected)) next.delete(id);
            return next;
        });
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
            if (!row) {
                container.scrollTop = 0;
                return;
            }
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
        if (!collapsed.has(id) || !tree.children.has(id) || query) return;
        const timer = window.setTimeout(() => expand(id), 540);
        return () => clearTimeout(timer);
    }, [drop, collapsed, query, tree]);

    function expand(id: number) {
        setCollapsed((previous) => {
            const next = new Set(previous);
            next.delete(id);
            return next;
        });
    }

    function toggle(id: number) {
        setCollapsed((previous) => {
            const next = new Set(previous);
            if (!next.delete(id)) next.add(id);
            return next;
        });
    }

    function select(page: Page) {
        if (busy) return;
        setFocus(page.id);
        if (query) {
            setSearch('');
            setGlobalSearch(false);
        }
        if (tree.children.has(page.id) && !query && (page.id === selected || collapsed.has(page.id))) toggle(page.id);
        if (page.id !== selected) onSelect(page.id);
    }

    function navigate(event: KeyboardEvent) {
        if (!current || !event.currentTarget.contains(event.target as Node)) return;
        if (manage && (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10'))) {
            const row = document.getElementById('catalogue-page-' + current.page.id);
            if (row) {
                event.preventDefault();
                openCatalogueMenu(row);
            }
            return;
        }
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
                else if (current.level > 1) next = page.parent_id ?? next;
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
        const surface = event.currentTarget.getAttribute('data-page-surface');
        if (target && surface && tree.path(target.id).has(dragged.id)) return null;
        if (target && (surface === 'section' || surface === 'group')) return { kind: 'inside', target };
        if (target && surface === 'card') {
            return { kind: event.clientX < rect.left + rect.width / 2 ? 'before' : 'after', target };
        }
        if (target && (surface === 'folder' || event.currentTarget.hasAttribute('data-tab'))) {
            if (target.id === dragged.id) return null;
            const x = (event.clientX - rect.left) / rect.width;
            return { kind: x < 0.2 ? 'before' : x > 0.8 ? 'after' : 'inside', target };
        }
        if (!target || (dragged.parent_id !== null && event.clientX - rect.left < 18))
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
            expand(dest.target.id);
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

    function begin(event: DragEvent, page: Page) {
        if (!manage || busy) {
            event.preventDefault();
            return;
        }
        event.dataTransfer.setData('application/x-plus-page', String(page.id));
        event.dataTransfer.effectAllowed = 'move';
        setDragged(page);
    }

    function directoryTarget(page: Page, surface: Surface, style: string) {
        const handle = surface !== 'section';
        const mark = drop?.target?.id === page.id ? drop.kind : null;
        return {
            'data-page-surface': surface,
            draggable: handle && manage && !busy,
            onDragStart: handle ? (event: DragEvent) => begin(event, page) : undefined,
            onDragOver(event: DragEvent) {
                event.stopPropagation();
                hover(event, page);
            },
            onDragLeave(event: DragEvent) {
                if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setDrop(null);
            },
            onDrop(event: DragEvent) {
                event.stopPropagation();
                place(event, page);
            },
            className: cn(
                style,
                handle && manage && !busy && 'cursor-grab active:cursor-grabbing',
                handle && dragged?.id === page.id && 'opacity-45',
                (mark === 'inside' || mark === 'offers') && 'bg-primary/10 ring-2 ring-primary ring-inset',
                mark === 'before' && 'shadow-[-4px_0_0_-1px_var(--primary)]',
                mark === 'after' && 'shadow-[4px_0_0_-1px_var(--primary)]',
            ),
        };
    }

    return (
        <>
            <PageHeader
                title="Catalogue"
                description={
                    manage
                        ? 'Drag a page between cards to reorder it, or onto a section heading or tab to move it there.'
                        : 'Browse shop pages, furniture and bundles.'
                }
                actions={
                    <>
                        <div className="relative min-w-0">
                            <SearchIcon
                                aria-hidden
                                className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
                            />
                            <Input
                                type="search"
                                className="w-44 pl-8 sm:w-52 pointer-coarse:h-11"
                                aria-label="Search pages"
                                placeholder={hasPages && !globalSearch ? 'Search ' + tab.caption : 'Search all pages'}
                                value={search}
                                onChange={(event) => {
                                    setSearch(event.target.value);
                                    if (!event.target.value.trim()) setGlobalSearch(false);
                                }}
                                onKeyDown={(event) => {
                                    if (event.key === 'Enter' && query) {
                                        const match =
                                            rows.find(
                                                ({ page }) =>
                                                    String(page.id) === query || page.caption.toLowerCase() === query,
                                            ) ?? rows.find(({ page }) => page.caption.toLowerCase().includes(query));
                                        if (match) select(match.page);
                                    }
                                    if (event.key === 'ArrowDown' && rows.length) {
                                        event.preventDefault();
                                        setFocus(rows[0].page.id);
                                        list.current?.focus();
                                        if (list.current) list.current.scrollTop = 0;
                                    }
                                }}
                            />
                        </div>
                        {manage && (
                            <Button
                                variant="outline"
                                className="pointer-coarse:h-11"
                                disabled={busy}
                                onClick={() => onCreate(null)}
                            >
                                <PlusIcon />
                                New page
                            </Button>
                        )}
                    </>
                }
            />
            {roots.length > 0 && (
                <nav
                    ref={tabs}
                    aria-label="Shop tabs"
                    className="mb-4 flex gap-1 overflow-x-auto rounded-xl border bg-muted/40 p-1 [scrollbar-width:thin]"
                >
                    {roots.map((item) => {
                        const spot = drop?.target?.id === item.id ? drop.kind : null;
                        return menu(
                            item,
                            <button
                                type="button"
                                key={item.id}
                                data-tab
                                aria-current={tab?.id === item.id ? 'page' : undefined}
                                disabled={busy}
                                title={item.caption + (!item.visible ? ' (hidden)' : !item.enabled ? ' (off)' : '')}
                                draggable={manage && !busy}
                                onDragStart={(event) => begin(event, item)}
                                onDragOver={(event) => hover(event, item)}
                                onDragLeave={(event) => {
                                    if (!event.currentTarget.contains(event.relatedTarget as Node | null))
                                        setDrop(null);
                                }}
                                onDrop={(event) => place(event, item)}
                                className={cn(
                                    'relative flex shrink-0 items-center gap-2 rounded-lg border border-transparent px-3 py-2 text-sm font-medium whitespace-nowrap text-muted-foreground outline-offset-[-2px] hover:bg-muted hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring aria-current:border-border aria-current:bg-card aria-current:text-foreground aria-current:shadow-xs motion-safe:transition-colors motion-safe:duration-150 max-sm:min-h-11',
                                    (!item.visible || !item.enabled) && 'opacity-70 aria-current:opacity-100',
                                    dragged?.id === item.id && 'opacity-45',
                                    (spot === 'inside' || spot === 'offers') &&
                                        'ring-2 ring-primary ring-inset text-primary',
                                )}
                                onClick={() => {
                                    setSearch('');
                                    setGlobalSearch(false);
                                    onSelect(item.id);
                                }}
                            >
                                <PageIcon icon={item.icon} />
                                {item.caption}
                                {(spot === 'before' || spot === 'after') && (
                                    <span
                                        className={cn(
                                            'pointer-events-none absolute inset-y-0 w-0.5 rounded-full bg-primary',
                                            spot === 'before' ? '-left-1' : '-right-1',
                                        )}
                                    />
                                )}
                            </button>,
                        );
                    })}
                </nav>
            )}
            <div
                className={cn(
                    'grid min-w-0 grid-cols-1 items-start gap-4',
                    showTree && 'lg:grid-cols-[17rem_minmax(0,1fr)] xl:grid-cols-[19rem_minmax(0,1fr)]',
                )}
            >
                {showTree && (
                    <section
                        aria-label="Catalogue pages"
                        className="lg:sticky lg:top-3 flex min-w-0 flex-col overflow-hidden rounded-xl border bg-card text-sm shadow-xs"
                    >
                        <div className="flex items-center justify-between gap-2 p-3 pl-4">
                            <h2 className="truncate font-semibold">
                                {allSections ? 'All sections' : tab?.caption}
                                {query && (
                                    <span className="ml-2 font-normal text-muted-foreground tabular-nums">
                                        {rows.length}
                                    </span>
                                )}
                            </h2>
                            {query && hasPages ? (
                                <Button
                                    size="sm"
                                    variant="outline"
                                    className="pointer-coarse:h-11"
                                    onClick={() => setGlobalSearch(!globalSearch)}
                                >
                                    {globalSearch ? 'This section' : 'Search all'}
                                </Button>
                            ) : (
                                !query &&
                                rows.some((r) => r.expanded !== undefined) && (
                                    <Button
                                        size="sm"
                                        variant="ghost"
                                        className="text-xs text-muted-foreground pointer-coarse:h-11"
                                        onClick={() =>
                                            setCollapsed(
                                                collapsed.size
                                                    ? new Set()
                                                    : new Set(
                                                          rows.filter((row) => row.expanded).map((row) => row.page.id),
                                                      ),
                                            )
                                        }
                                    >
                                        {collapsed.size ? 'Expand all' : 'Collapse all'}
                                    </Button>
                                )
                            )}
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
                                {rows.map(({ page, level, expanded, index, size }, rowIndex) => {
                                    const active = page.id === selected;
                                    const spot = drop?.target?.id === page.id ? drop.kind : null;

                                    return menu(
                                        page,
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
                                            onDragStart={(event) => begin(event, page)}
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
                                            className={cn(
                                                'group relative flex h-9 cursor-pointer items-center gap-1.5 rounded-md pr-2 select-none active:scale-[.99] pointer-coarse:h-11',
                                                tree.children.has(page.id) &&
                                                    'mt-1 border-t bg-muted/60 font-semibold first:mt-0 first:border-none',
                                                rowIndex > 0 &&
                                                    rows[rowIndex - 1].level > level &&
                                                    !tree.children.has(page.id) &&
                                                    'mt-1 border-t',
                                                current?.page.id === page.id &&
                                                    'group-focus-visible/tree:ring-2 group-focus-visible/tree:ring-ring group-focus-visible/tree:ring-inset',
                                                active ? 'bg-primary/10 font-medium text-primary' : 'hover:bg-muted',
                                                dragged?.id === page.id && 'opacity-45',
                                                (spot === 'inside' || spot === 'offers') &&
                                                    'bg-primary/15 text-primary ring-2 ring-primary ring-inset',
                                            )}
                                        >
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
                                                    {!page.enabled && (
                                                        <span className="text-xs text-muted-foreground">Off</span>
                                                    )}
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
                                                    className={cn(
                                                        'pointer-events-none absolute inset-x-0 z-10 h-0.5 rounded-full bg-primary before:absolute before:-top-0.5 before:size-1.5 before:rounded-full before:bg-primary',
                                                        spot === 'before' ? '-top-px' : '-bottom-px',
                                                    )}
                                                />
                                            )}
                                        </div>,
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
                )}
                <PageDrag.Provider value={directoryTarget}>{children}</PageDrag.Provider>
            </div>
        </>
    );
}
