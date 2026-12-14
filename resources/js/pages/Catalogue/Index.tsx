import { router } from '@inertiajs/react';
import { cn } from 'cn';
import { ArrowLeft, ArrowRight, ChevronRight, FolderInput, FolderPlus, Pencil, Search, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import { Notice } from '@/components/hotel-editor';
import { PageHeader } from '@/components/page-header';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useCan } from '@/hooks/use-can';
import { PageBanner, PageIcon } from './Icons';
import { OfferGrid } from './OfferGrid';
import { PageActions, pagePath, type Action } from './PageActions';
import { PageTree } from './PageTree';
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
    const children = pages.filter((item) => item.parent_id === current?.id);
    const offers = catalogue?.offers ?? [];
    const selected = selection.filter((id) => offers.some((item) => item.id === id));
    const clear = () => setSelection([]);

    function visit(id: number, n = 1, term = '') {
        if (busy) return;
        router.get(
            '/catalogue',
            { page_id: id, page: n, q: term.trim() || undefined },
            { preserveState: true, preserveScroll: true, onSuccess: clear },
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
        save('moves', { page_id: current.id, target_id: target.id, offer_ids: JSON.stringify(ids), before_id: before });
    }

    function saved(done: Action, updated: Page[]) {
        setAction(null);
        clear();
        if (done.kind === 'create') {
            const added = updated.filter((item) => !pages.some((prev) => prev.id === item.id));
            if (added.length === 1) visit(added[0].id);
        } else if (done.kind === 'delete') {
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
            <PageHeader
                title="Catalogue"
                description={
                    manage
                        ? 'Drop a page on another to nest it. Drop between pages to change the order.'
                        : 'Browse shop pages, furniture and bundles.'
                }
            />
            {!catalogue ? (
                <Notice>{problem}</Notice>
            ) : (
                <>
                    {roots.length > 0 && (
                        <nav
                            aria-label="Shop tabs"
                            className="mb-4 flex gap-1 overflow-x-auto rounded-xl border bg-muted/40 p-1 [scrollbar-width:thin]"
                        >
                            {roots.map((item) => (
                                <button
                                    type="button"
                                    key={item.id}
                                    aria-current={path[0]?.id === item.id ? 'page' : undefined}
                                    disabled={busy}
                                    className={cn(
                                        'flex shrink-0 items-center gap-2 rounded-lg border border-transparent px-3 py-2 text-sm font-medium whitespace-nowrap text-muted-foreground outline-offset-[-2px] hover:bg-muted hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring aria-current:border-border aria-current:bg-card aria-current:text-foreground aria-current:shadow-xs motion-safe:transition-colors motion-safe:duration-150 max-sm:min-h-11',
                                        (!item.visible || !item.enabled) && 'opacity-65',
                                    )}
                                    onClick={() => visit(item.id)}
                                >
                                    <PageIcon icon={item.icon} />
                                    {item.caption}
                                </button>
                            ))}
                        </nav>
                    )}
                    <div className="grid min-w-0 items-start gap-4 lg:grid-cols-[17rem_minmax(0,1fr)] xl:grid-cols-[19rem_minmax(0,1fr)]">
                        <PageTree
                            pages={pages}
                            selected={current?.id ?? null}
                            manage={manage}
                            busy={busy}
                            onSelect={visit}
                            onMove={move}
                            onDropOffers={(target) => transfer(target, selected, null)}
                            onCreate={(parent) => setAction({ kind: 'create', parent })}
                        />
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
                                {frontPage && (
                                    <ShopSections
                                        roots={roots.filter((item) => item.id !== current.id)}
                                        pages={pages}
                                        visit={visit}
                                        busy={busy}
                                    />
                                )}
                                {children.length > 0 && (
                                    <nav
                                        aria-label="Subpages"
                                        className="flex max-h-52 flex-wrap gap-1.5 overflow-auto"
                                    >
                                        {children.map((item) => (
                                            <Button
                                                variant="secondary"
                                                key={item.id}
                                                disabled={busy}
                                                onClick={() => visit(item.id)}
                                                className="max-w-full max-sm:min-h-11"
                                            >
                                                <PageIcon icon={item.icon} />
                                                <span className="truncate">{item.caption}</span>
                                                <ChevronRight />
                                            </Button>
                                        ))}
                                    </nav>
                                )}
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
                                            placeholder="Offer ID or furniture name"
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
                                />
                            </section>
                        ) : (
                            <Notice>No shop pages yet.</Notice>
                        )}
                    </div>
                    {manage && (
                        <PageActions pages={pages} action={action} onClose={() => setAction(null)} onSaved={saved} />
                    )}
                </>
            )}
        </>
    );
}

function ShopSections({
    roots,
    pages,
    visit,
    busy,
}: {
    roots: Page[];
    pages: Page[];
    visit: (id: number) => void;
    busy: boolean;
}) {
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
                return (
                    <button
                        type="button"
                        disabled={busy}
                        key={item.id}
                        onClick={() => visit(item.id)}
                        className="group flex items-center gap-3 rounded-xl border p-3 text-left hover:border-primary/50 hover:bg-primary/5 motion-safe:transition-colors motion-safe:duration-150"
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
                    </button>
                );
            })}
        </nav>
    );
}
