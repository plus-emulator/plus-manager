import { router } from '@inertiajs/react';
import {
    ArrowDownAZ,
    LockKeyhole,
    ArrowLeft,
    ArrowRight,
    ChevronRight,
    FolderInput,
    FolderPlus,
    Pencil,
    Search,
    Trash2,
    X,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { CatalogueMenu } from './CatalogueMenu';
import { Notice } from '@/components/hotel-editor';
import { PageHeader } from '@/components/page-header';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useCan } from '@/hooks/use-can';
import { PageBanner, PageIcon } from './Icons';
import { OfferGrid } from './OfferGrid';
import { PageActions, pagePath, type Action } from './PageActions';
import { PageTree, pageIndex, usePageDrag, type PageMenu } from './PageTree';
import type { Page, Offer } from './types';

type Catalogue = {
    pages: Page[];
    selected: number | null;
    offers: Offer[];
    more: boolean;
    next_offer_id: number | null;
};
type Props = { catalogue: Catalogue | null; problem: string | null; page: number; q: string };

export default function Index({ catalogue, problem, page, q }: Props) {
    const manage = useCan()('catalogue.manage');
    const [busy, setBusy] = useState(false);
    const [action, setAction] = useState<Action | null>(null);
    const [selection, setSelection] = useState<number[]>([]);
    const pages = catalogue?.pages ?? [];
    const path = pagePath(pages, catalogue?.selected ?? null);
    const current = path.at(-1);
    const roots = pages.filter((item) => item.parent_id === null);
    const frontPage = current?.layout.startsWith('frontpage') && !current.offer_count;
    const tree = useMemo(() => pageIndex(catalogue?.pages ?? []), [catalogue?.pages]);
    const childCount = (page: Page) => tree.children.get(page.id)?.length ?? 0;
    const directory = current && !current.offer_count && childCount(current) > 0;
    const offers = catalogue?.offers ?? [];
    const selected = selection.filter((id) => offers.some((item) => item.id === id));
    const clear = () => setSelection([]);

    const menu: PageMenu = (item, trigger) => {
        if (!manage) return trigger;
        const actions = [
            { label: 'Edit page', icon: Pencil, run: () => setAction({ kind: 'edit', page: item }) },
            { label: 'Move page', icon: FolderInput, run: () => setAction({ kind: 'move', page: item }) },
            {
                label: 'Add subpage',
                icon: FolderPlus,
                run: () => setAction({ kind: 'create', parent: item.id }),
            },
            ...(childCount(item) > 1
                ? [
                      {
                          label: 'Sort children A-Z',
                          icon: ArrowDownAZ,
                          run: () => setAction({ kind: 'sort', page: item }),
                      },
                  ]
                : []),
            {
                label: 'Delete page',
                icon: Trash2,
                run: () => setAction({ kind: 'delete', page: item }),
                disabled: !item.can_delete,
                destructive: true,
            },
        ];
        return (
            <CatalogueMenu
                key={item.id}
                actions={busy ? actions.map((action) => ({ ...action, disabled: true })) : actions}
            >
                {trigger}
            </CatalogueMenu>
        );
    };

    function visit(id: number, n = 1, term = '') {
        if (busy) return;
        router.get(
            '/catalogue',
            { page_id: id, page: n, q: term.trim() || undefined },
            { preserveState: true, preserveScroll: id === current?.id, onSuccess: clear },
        );
    }

    function save(url: string, data: Record<string, string | number | null>) {
        if (!manage || busy) return;
        setBusy(true);
        router.post('/catalogue/' + url, data, {
            preserveScroll: true,
            onSuccess: clear,
            onFinish: () => setBusy(false),
        });
    }

    function move(page: Page, parent: number | null, before: number | null) {
        save('page-moves', {
            page_id: page.id,
            previous_parent_id: page.parent_id,
            previous_position: page.position,
            parent_id: parent,
            before_id: before,
        });
    }

    function transfer(target: Page, ids: number[], before: number | null) {
        if (!current || !ids.length || busy || !manage) return;
        const picked = offers.filter((item) => ids.includes(item.id));
        if (picked.length !== ids.length) return;
        if (target.id !== current.id) {
            setAction({ kind: 'transfer', page: current, target, offers: picked });
            return;
        }
        save('moves', {
            page_id: current.id,
            target_id: target.id,
            offer_ids: JSON.stringify(ids),
            before_id: before,
        });
    }

    function saved(done: Action, updated: Page[]) {
        setAction(null);
        clear();
        if (done.kind === 'create') {
            const added = updated.filter((item) => !pages.some((prev) => prev.id === item.id));
            if (added.length === 1) visit(added[0].id);
        } else if (done.kind === 'delete' && done.page.id === current?.id) {
            const parent = done.page.parent_id ?? updated.find((item) => item.parent_id === null)?.id;
            if (parent !== undefined) visit(parent);
        } else if (
            (done.kind === 'transfer' || done.kind === 'remove') &&
            done.offers.length === offers.length &&
            page > 1 &&
            !catalogue?.more
        ) {
            visit(done.page.id, page - 1, q);
        }
    }

    return (
        <>
            {!catalogue ? (
                <>
                    <PageHeader title="Catalogue" />
                    <Notice>{problem}</Notice>
                </>
            ) : (
                <>
                    <PageTree
                        pages={pages}
                        tab={path[0]}
                        menu={menu}
                        tree={tree}
                        selected={current?.id ?? null}
                        manage={manage}
                        busy={busy}
                        onSelect={visit}
                        onMove={move}
                        onDropOffers={(target) => transfer(target, selected, null)}
                        onCreate={(parent) => setAction({ kind: 'create', parent })}
                    >
                        {current ? (
                            <section
                                aria-label="Shop page"
                                aria-busy={busy}
                                className="grid min-w-0 grid-cols-1 gap-4 rounded-xl border bg-card p-3 sm:p-4"
                            >
                                <div className="flex flex-wrap items-center justify-between gap-3">
                                    <div className="grid min-w-0 gap-1">
                                        {path.length > 1 && (
                                            <nav
                                                aria-label="Parent pages"
                                                className="flex flex-wrap items-center text-xs text-muted-foreground"
                                            >
                                                {path.slice(0, -1).map((item) => (
                                                    <button
                                                        key={item.id}
                                                        type="button"
                                                        className="flex items-center gap-1 py-1 pr-1 hover:text-foreground"
                                                        disabled={busy}
                                                        onClick={() => visit(item.id)}
                                                    >
                                                        {item.caption}
                                                        <ChevronRight aria-hidden className="size-3" />
                                                    </button>
                                                ))}
                                            </nav>
                                        )}
                                        <div className="flex flex-wrap items-center gap-2">
                                            <PageIcon icon={current.icon} />
                                            <h2 className="text-lg font-semibold wrap-anywhere">{current.caption}</h2>
                                            {current.required_permission && (
                                                <Badge
                                                    variant="outline"
                                                    className="max-w-full"
                                                    title={current.required_permission}
                                                >
                                                    <LockKeyhole />
                                                    <span className="truncate capitalize">
                                                        {current.required_permission
                                                            .replace(/^catalog\.pages\./, '')
                                                            .replace(/[._-]/g, ' ')}
                                                    </span>
                                                </Badge>
                                            )}
                                            {!current.visible && <Badge variant="secondary">Hidden</Badge>}
                                            {!current.enabled && <Badge variant="destructive">Disabled</Badge>}
                                        </div>
                                        <p className="text-xs wrap-anywhere text-muted-foreground">
                                            #{current.id} · {current.layout} · {current.offer_count.toLocaleString()}{' '}
                                            {current.offer_count === 1 ? 'offer' : 'offers'}
                                        </p>
                                    </div>
                                    {manage && (
                                        <div className="flex flex-wrap items-center gap-1.5 max-sm:[&_button]:min-h-11">
                                            <Button
                                                variant="outline"
                                                aria-label="Edit page"
                                                disabled={busy}
                                                onClick={() => setAction({ kind: 'edit', page: current })}
                                            >
                                                <Pencil />
                                                Edit
                                            </Button>
                                            <Button
                                                variant="outline"
                                                aria-label="Move page"
                                                disabled={busy}
                                                onClick={() => setAction({ kind: 'move', page: current })}
                                            >
                                                <FolderInput />
                                                Move
                                            </Button>
                                            <Button
                                                variant="outline"
                                                disabled={busy}
                                                onClick={() => setAction({ kind: 'create', parent: current.id })}
                                            >
                                                <FolderPlus />
                                                Add subpage
                                            </Button>
                                            {childCount(current) > 1 && (
                                                <Button
                                                    aria-label="Sort children A-Z"
                                                    title="Sort children A-Z"
                                                    variant="outline"
                                                    disabled={busy}
                                                    onClick={() => setAction({ kind: 'sort', page: current })}
                                                >
                                                    <ArrowDownAZ />
                                                    Sort A-Z
                                                </Button>
                                            )}
                                            {current.can_delete && (
                                                <Button
                                                    variant="destructive"
                                                    aria-label="Delete empty page"
                                                    title="Delete empty page"
                                                    disabled={busy}
                                                    onClick={() => setAction({ kind: 'delete', page: current })}
                                                >
                                                    <Trash2 />
                                                </Button>
                                            )}
                                        </div>
                                    )}
                                </div>
                                {current.header && <PageBanner name={current.header} />}
                                {(current.offer_count > 0 || q || page > 1) && (
                                    <form
                                        key={current.id + ':' + q}
                                        className="flex flex-wrap items-center gap-2 border-t pt-4"
                                        onSubmit={(event) => {
                                            event.preventDefault();
                                            visit(
                                                current.id,
                                                1,
                                                event.currentTarget.querySelector('input')?.value ?? '',
                                            );
                                        }}
                                    >
                                        <Input
                                            className="min-w-32 flex-1 max-sm:h-11"
                                            type="search"
                                            name="q"
                                            maxLength={100}
                                            defaultValue={q}
                                            aria-label="Find offers"
                                            placeholder="Offer, furniture or badge code"
                                        />
                                        <Button type="submit" variant="outline" disabled={busy} className="max-sm:h-11">
                                            <Search />
                                            Find
                                        </Button>
                                        {q && (
                                            <Button
                                                type="button"
                                                variant="ghost"
                                                onClick={() => visit(current.id)}
                                                disabled={busy}
                                            >
                                                <X />
                                                Clear
                                            </Button>
                                        )}
                                        {(page > 1 || catalogue.more) && (
                                            <div className="flex items-center gap-2 text-xs text-muted-foreground tabular-nums">
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    aria-label="Previous offers"
                                                    disabled={busy || page <= 1}
                                                    onClick={() => visit(current.id, page - 1, q)}
                                                >
                                                    <ArrowLeft />
                                                </Button>
                                                Page {page}
                                                <Button
                                                    type="button"
                                                    variant="outline"
                                                    aria-label="Next offers"
                                                    disabled={busy || !catalogue.more}
                                                    onClick={() => visit(current.id, page + 1, q)}
                                                >
                                                    <ArrowRight />
                                                </Button>
                                            </div>
                                        )}
                                    </form>
                                )}
                                <OfferGrid
                                    key={[current.id, q, page].join(':')}
                                    pages={pages}
                                    page={current}
                                    offers={offers}
                                    nextOfferId={catalogue.next_offer_id}
                                    selected={selected}
                                    onSelect={setSelection}
                                    manage={manage}
                                    busy={busy}
                                    onMove={transfer}
                                    onDelete={(ids) =>
                                        setAction({
                                            kind: 'remove',
                                            page: current,
                                            offers: offers.filter((item) => ids.includes(item.id)),
                                        })
                                    }
                                    onSaved={clear}
                                    overview={Boolean(directory || frontPage)}
                                />
                                {frontPage && (
                                    <ShopSections
                                        menu={menu}
                                        roots={roots.filter((item) => item.id !== current.id)}
                                        pages={pages}
                                        visit={visit}
                                        busy={busy}
                                    />
                                )}
                                {directory && (
                                    <PageDirectory
                                        menu={menu}
                                        page={current}
                                        groups={tree.children}
                                        visit={visit}
                                        busy={busy}
                                    />
                                )}
                            </section>
                        ) : (
                            <Notice>No shop pages yet.</Notice>
                        )}
                    </PageTree>
                    {manage && (
                        <PageActions pages={pages} action={action} onClose={() => setAction(null)} onSaved={saved} />
                    )}
                </>
            )}
        </>
    );
}

function ShopSections({
    menu,
    roots,
    pages,
    visit,
    busy,
}: {
    menu: PageMenu;
    roots: Page[];
    pages: Page[];
    visit: (id: number) => void;
    busy: boolean;
}) {
    const target = usePageDrag();
    const summary = new Map<number, { pages: number; offers: number }>();
    const byId = new Map(pages.map((item) => [item.id, item]));
    for (const page of pages) {
        let root = page;
        const seen = new Set<number>();
        while (root.parent_id !== null && !seen.has(root.id)) {
            seen.add(root.id);
            const parent = byId.get(root.parent_id);
            if (!parent) break;
            root = parent;
        }
        const total = summary.get(root.id) ?? { pages: 0, offers: 0 };
        summary.set(root.id, { pages: total.pages + 1, offers: total.offers + page.offer_count });
    }
    return (
        <nav aria-label="Shop sections" className="grid gap-2 grid-cols-[repeat(auto-fit,minmax(min(100%,13rem),1fr))]">
            {roots.map((item) => {
                const total = summary.get(item.id);
                return menu(
                    item,
                    <button
                        type="button"
                        disabled={busy}
                        key={item.id}
                        onClick={() => visit(item.id)}
                        {...target(
                            item,
                            'folder',
                            'group flex items-center gap-3 rounded-xl border p-3 text-left hover:border-primary/50 hover:bg-primary/5 motion-safe:transition-colors motion-safe:duration-150',
                        )}
                    >
                        <span className="grid size-10 shrink-0 place-items-center rounded-lg border bg-muted/50">
                            <PageIcon icon={item.icon} />
                        </span>
                        <span className="grid min-w-0 flex-1 gap-1">
                            <span className="truncate text-sm font-medium">{item.caption}</span>
                            <span className="text-xs text-muted-foreground">
                                {total?.pages} {total?.pages === 1 ? 'page' : 'pages'} ·{' '}
                                {total?.offers.toLocaleString()} {total?.offers === 1 ? 'offer' : 'offers'}
                            </span>
                        </span>
                        <ChevronRight className="size-4 text-muted-foreground group-hover:text-primary" />
                    </button>,
                );
            })}
        </nav>
    );
}

function PageDirectory({
    menu,
    page,
    groups,
    visit,
    busy,
}: {
    menu: PageMenu;
    page: Page;
    groups: ReturnType<typeof pageIndex>['children'];
    visit: (id: number) => void;
    busy: boolean;
}) {
    const target = usePageDrag();
    const sections: { path: Page[]; destinations: Page[] }[] = [];
    const seen = new Set<number>();
    function collect(parent: Page, path: Page[]) {
        if (seen.has(parent.id)) return;
        seen.add(parent.id);
        const children = groups.get(parent.id) ?? [];
        const destinations = children.filter((item) => !groups.has(item.id));
        if (destinations.length || path.length) sections.push({ path, destinations });
        for (const child of children) {
            if (groups.has(child.id)) collect(child, [...path, child]);
        }
    }
    collect(page, []);
    return (
        <nav aria-label="Subpages" className="grid min-w-0 grid-cols-1 gap-5">
            {sections.map(({ path, destinations }) => {
                const parent = path.at(-1);
                return (
                    <div
                        key={parent?.id ?? page.id}
                        {...target(parent ?? page, 'section', 'grid min-w-0 grid-cols-1 gap-2 rounded-lg')}
                    >
                        {parent && (
                            <div className="flex flex-wrap items-center gap-1 border-t pt-2">
                                {path.map((ancestor) =>
                                    menu(
                                        ancestor,
                                        <button
                                            type="button"
                                            disabled={busy}
                                            key={ancestor.id}
                                            onClick={() => visit(ancestor.id)}
                                            {...target(
                                                ancestor,
                                                'group',
                                                'flex min-h-8 max-w-full items-center gap-2 rounded-md px-1 text-sm font-semibold hover:bg-muted focus-visible:outline-ring pointer-coarse:min-h-11',
                                            )}
                                        >
                                            <PageIcon icon={ancestor.icon} />
                                            <span className="truncate">{ancestor.caption}</span>
                                            {ancestor.offer_count > 0 && (
                                                <span className="text-xs font-normal text-muted-foreground">
                                                    {ancestor.offer_count}{' '}
                                                    {ancestor.offer_count === 1 ? 'offer' : 'offers'}
                                                </span>
                                            )}
                                            <ChevronRight className="size-4 shrink-0 text-muted-foreground" />
                                        </button>,
                                    ),
                                )}
                            </div>
                        )}
                        {destinations.length > 0 && (
                            <div className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,12.5rem),1fr))] gap-2">
                                {destinations.map((item) =>
                                    menu(
                                        item,
                                        <button
                                            type="button"
                                            key={item.id}
                                            disabled={busy}
                                            onClick={() => visit(item.id)}
                                            {...target(
                                                item,
                                                'card',
                                                'group flex min-h-14 min-w-0 items-center gap-2.5 rounded-lg border px-3 py-2 text-left hover:border-primary/50 hover:bg-primary/5 focus-visible:outline-ring motion-safe:transition-colors motion-safe:duration-150',
                                            )}
                                        >
                                            <PageIcon icon={item.icon} />
                                            <span className="grid min-w-0 flex-1 gap-0.5">
                                                <span className="text-sm font-medium wrap-anywhere">
                                                    {item.caption}
                                                </span>
                                                <span className="text-xs text-muted-foreground">
                                                    {item.offer_count.toLocaleString()}{' '}
                                                    {item.offer_count === 1 ? 'offer' : 'offers'}
                                                    {!item.enabled ? ' · Off' : !item.visible ? ' · Hidden' : ''}
                                                </span>
                                            </span>
                                            <ChevronRight className="size-4 shrink-0 text-muted-foreground group-hover:text-primary" />
                                        </button>,
                                    ),
                                )}
                            </div>
                        )}
                    </div>
                );
            })}
        </nav>
    );
}
