import { cn } from 'cn';
import {
    ArrowLeft,
    ArrowRight,
    Check,
    CircleDollarSign,
    Coins,
    Gem,
    FolderInput,
    Pencil,
    MousePointerClick,
    Package,
    ShoppingBag,
    Trash2,
} from 'lucide-react';
import { useRef, useState, type DragEvent } from 'react';
import { Button } from '@/components/ui/button';
import { CatalogueMenu } from './CatalogueMenu';
import { ProductIcon } from './Icons';
import { usePageDrag } from './PageTree';
import { currency, MoveOffers, OfferEditors } from './OfferDialogs';
import type { Offer, Page, Product } from './types';
import { useOfferMarquee } from './useOfferMarquee';

type Props = {
    pages: Page[];
    page: Page;
    offers: Offer[];
    nextOfferId: number | null;
    overview: boolean;
    selected: number[];
    onSelect: (ids: number[]) => void;
    manage: boolean;
    busy: boolean;
    onMove: (target: Page, ids: number[], before: number | null) => void;
    onDelete: (ids: number[]) => void;
    onSaved: () => void;
};

function productName(product: Product) {
    if (product.kind === 'badge') return product.badge_code ? 'Badge ' + product.badge_code : 'Badge';
    return product.public_name || product.item_name || [product.kind, product.extra_param].join(' ').trim();
}

function title(offer: Offer) {
    if (offer.products.length === 1 && offer.products[0].kind === 'badge') return productName(offer.products[0]);
    return (offer.products.length === 1 && offer.products[0].public_name) || offer.name || 'Offer #' + offer.id;
}

function previewProducts(products: Product[], limit: number) {
    const preview = products.slice(0, limit);
    if (!preview.some((product) => product.kind === 'badge')) {
        const badge = products.find((product) => product.kind === 'badge');
        if (badge) preview[limit - 1] = badge;
    }
    return preview;
}

function Price({ offer }: { offer: Offer }) {
    return (
        <span className="flex flex-wrap items-center justify-center gap-x-1.5 text-xs font-medium tabular-nums">
            {offer.credits > 0 && (
                <span className="inline-flex items-center gap-0.5">
                    <Coins className="size-3 text-amber-600 dark:text-amber-300" aria-hidden />
                    {offer.credits}
                    <span className="sr-only"> credits</span>
                </span>
            )}
            {offer.points > 0 && (
                <span className="inline-flex items-center gap-0.5">
                    {offer.points_type === 5 ? (
                        <Gem className="size-3 text-primary" aria-hidden />
                    ) : (
                        <CircleDollarSign className="size-3 text-violet-600 dark:text-violet-300" aria-hidden />
                    )}
                    {offer.points}
                    <span className="sr-only"> {currency(offer.points_type)}</span>
                </span>
            )}
            {!offer.credits && !offer.points && 'Free'}
        </span>
    );
}

function Preview({ offers }: { offers: Offer[] }) {
    const offer = offers[0];
    const single = offers.length === 1;
    const products = offers.flatMap((item) => item.products);
    if (!offer)
        return (
            <div className="grid gap-2 text-center text-xs text-muted-foreground @xl:py-12">
                <MousePointerClick aria-hidden className="mx-auto hidden size-7 @xl:block" />
                <p className="font-medium text-foreground">Select an offer to preview it</p>
                <p className="pointer-coarse:hidden">
                    Ctrl or ⌘ adds offers. Shift-click selects a range. Shift-drag draws a selection box.
                </p>
                <p className="hidden pointer-coarse:block">Tap several offers to select them together.</p>
            </div>
        );
    return (
        <div className="grid min-w-0 justify-items-center gap-1 text-center text-xs">
            <div className="flex h-24 w-full items-center justify-center rounded-lg border bg-linear-to-b from-primary/5 to-primary/15">
                {previewProducts(products, 3).map((product, index) => (
                    <ProductIcon
                        key={index}
                        product={product}
                        className={products.length === 1 ? 'size-20' : 'size-12'}
                    />
                ))}
                {!products.length && <ShoppingBag className="size-12 text-muted-foreground" aria-hidden />}
            </div>
            <h3 className="mt-1 text-sm font-semibold wrap-anywhere">
                {single ? title(offer) : offers.length + ' offers selected'}
            </h3>
            {single ? (
                <>
                    <p className="text-muted-foreground">
                        #{offer.id} · {offer.enabled ? 'Available' : 'Off sale'}
                    </p>
                    <p className="font-medium tabular-nums">
                        {offer.credits} credits
                        {offer.points > 0 && ' + ' + offer.points + ' ' + currency(offer.points_type)}
                    </p>
                    {offer.placements > 1 && (
                        <p className="text-muted-foreground">Shared by {offer.placements} pages</p>
                    )}
                </>
            ) : (
                <p className="text-muted-foreground">{offers.filter((item) => item.enabled).length} available</p>
            )}
            {products.length > 0 && (
                <ul className="mt-2 grid max-h-40 w-full gap-1 overflow-y-auto overscroll-contain border-t pt-2 text-left">
                    {products.map((product, index) => (
                        <li key={index} className="flex min-w-0 items-center gap-2">
                            <ProductIcon product={product} className="size-6 shrink-0" />
                            <div className="min-w-0 flex-1">
                                <p className="wrap-anywhere">{productName(product)}</p>
                                {product.furniture_id !== null && (
                                    <p className="text-muted-foreground">#{product.furniture_id}</p>
                                )}
                            </div>
                            <span className="tabular-nums">×{product.amount}</span>
                        </li>
                    ))}
                </ul>
            )}
        </div>
    );
}

export function OfferGrid({
    pages,
    page,
    offers,
    nextOfferId,
    overview,
    selected,
    onSelect,
    manage,
    busy,
    onMove,
    onDelete,
    onSaved,
}: Props) {
    const target = usePageDrag();
    const anchor = useRef<number | null>(null);
    const dragging = useRef<number[]>([]);
    const [marker, setMarker] = useState<{ id: number; after: boolean } | null>(null);
    const picked = offers.filter((offer) => selected.includes(offer.id));
    const ids = picked.map((offer) => offer.id);
    const visible = offers.map((offer) => offer.id);
    const all = picked.length === Math.min(100, visible.length);
    const first = visible.indexOf(ids[0]);
    const last = visible.indexOf(ids[ids.length - 1]);
    const editable = manage && !busy;
    const marquee = useOfferMarquee(ids, onSelect);
    const [dialog, setDialog] = useState<'move' | 'edit' | 'bundle' | null>(null);
    function dialogFor(kind: 'move' | 'edit' | 'bundle') {
        return {
            open: dialog === kind,
            onOpenChange: (open: boolean) => setDialog(open ? kind : null),
        };
    }
    function selectRange(start: number, end: number, original: number[]) {
        const a = visible.indexOf(visible.includes(start) ? start : end);
        const b = visible.indexOf(end);
        const range = visible.slice(Math.min(a, b), Math.max(a, b) + 1);
        onSelect([...new Set([...original, ...range])].slice(0, 100));
    }

    function toggleAll() {
        anchor.current = null;
        onSelect(all ? [] : visible.slice(0, 100));
    }

    function insertBefore(index: number) {
        return visible.slice(index).find((id) => !ids.includes(id)) ?? nextOfferId;
    }

    function stopDrag() {
        dragging.current = [];
        setMarker(null);
    }

    function dropSide(event: DragEvent<HTMLButtonElement>) {
        const rect = event.currentTarget.getBoundingClientRect();
        return event.clientX > rect.left + rect.width / 2;
    }

    return (
        <div className="@container grid min-w-0 grid-cols-1 gap-3">
            <div className="flex flex-wrap items-center gap-2 text-sm">
                {offers.length > 0 ? (
                    <>
                        <Button
                            variant="ghost"
                            className="max-sm:min-h-11"
                            disabled={busy || !offers.length}
                            onClick={toggleAll}
                        >
                            {all && offers.length ? 'Clear all' : 'Select all'}
                        </Button>
                        <span className="mr-auto text-xs text-muted-foreground tabular-nums" role="status">
                            {ids.length} selected
                        </span>
                    </>
                ) : overview ? (
                    <span
                        {...target(
                            page,
                            'section',
                            'mr-auto flex min-h-8 flex-1 items-center rounded-md text-sm font-medium',
                        )}
                    >
                        Shop pages
                    </span>
                ) : (
                    <span className="mr-auto text-sm text-muted-foreground">
                        {page.offer_count ? 'No matching offers.' : 'No offers on this page.'}
                    </span>
                )}
                {manage && (
                    <div className="flex flex-wrap items-center gap-1.5">
                        {offers.length > 0 && (
                            <>
                                <MoveOffers
                                    dialog={dialogFor('move')}
                                    pages={pages}
                                    page={page}
                                    disabled={busy || !ids.length}
                                    move={(target) => onMove(target, ids, null)}
                                />
                                <Button
                                    variant="destructive"
                                    className="max-sm:min-h-11"
                                    disabled={busy || !ids.length}
                                    onClick={() => onDelete(ids)}
                                >
                                    <Trash2 aria-hidden /> Remove
                                </Button>
                            </>
                        )}
                        <OfferEditors dialogFor={dialogFor} page={page} offers={picked} busy={busy} onSaved={onSaved} />
                    </div>
                )}
            </div>
            {offers.length ? (
                <div className="grid min-w-0 grid-cols-1 items-start gap-3 @xl:grid-cols-[minmax(0,1fr)_11.75rem]">
                    <div
                        role="group"
                        aria-label="Catalogue offers"
                        className="relative grid has-[.marquee:not([hidden])]:cursor-crosshair max-h-[60dvh] grid-cols-[repeat(auto-fill,minmax(5rem,1fr))] content-start gap-2 overflow-y-auto overscroll-contain rounded-lg border bg-muted/40 p-2 @xl:min-h-80"
                        tabIndex={-1}
                        onPointerDown={(event) => {
                            if (busy || !event.currentTarget.contains(event.target as Node)) return;
                            marquee.start(
                                event,
                                (id, original) => {
                                    if (anchor.current === null || !visible.includes(anchor.current))
                                        anchor.current = id;
                                    selectRange(anchor.current, id, original);
                                },
                                (id) => {
                                    anchor.current = id;
                                },
                            );
                        }}
                        onKeyDown={(event) => {
                            if (busy || marquee.active.current || !event.currentTarget.contains(event.target as Node))
                                return;
                            if (
                                ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(event.key)
                            ) {
                                const buttons =
                                    event.currentTarget.querySelectorAll<HTMLButtonElement>('[data-offer-id]');
                                const index = Array.from(buttons).findIndex((button) => button === event.target);
                                if (index < 0) return;
                                event.preventDefault();
                                const columns = getComputedStyle(event.currentTarget).gridTemplateColumns.split(
                                    ' ',
                                ).length;
                                const destinations: Record<string, number> = {
                                    ArrowLeft: index - 1,
                                    ArrowRight: index + 1,
                                    ArrowUp: index - columns,
                                    ArrowDown: index + columns,
                                    Home: 0,
                                    End: visible.length - 1,
                                };
                                const next = destinations[event.key];
                                if (!buttons[next]) return;
                                buttons[next].focus();
                                if (event.shiftKey) {
                                    anchor.current ??= visible[index];
                                    selectRange(anchor.current, visible[next], []);
                                } else anchor.current = visible[next];
                            }
                            if (event.key === 'Escape') {
                                anchor.current = null;
                                onSelect([]);
                            }
                            if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'a') {
                                event.preventDefault();
                                onSelect(visible.slice(0, 100));
                            }
                        }}
                    >
                        <div
                            hidden
                            aria-hidden
                            ref={marquee.overlay}
                            className="marquee pointer-events-none absolute top-0 left-0 z-20 rounded-sm border border-primary bg-primary/15 ring-1 ring-background/50"
                        />
                        {offers.map((offer, index) => {
                            const active = ids.includes(offer.id);
                            const item = offer.products[0];
                            const bundle = offer.products.length > 1;
                            const label = title(offer);
                            const badgeCode =
                                bundle && offer.products.find((product) => product.badge_code)?.badge_code;
                            const group = active ? ids : [offer.id];
                            return (
                                <CatalogueMenu
                                    key={offer.id}
                                    onOpen={() => {
                                        if (!active) {
                                            anchor.current = offer.id;
                                            onSelect(group);
                                        }
                                    }}
                                    actions={
                                        editable
                                            ? [
                                                  {
                                                      label:
                                                          group.length > 1
                                                              ? 'Edit ' + group.length + ' offers'
                                                              : 'Edit offer',
                                                      icon: Pencil,
                                                      run: () => setDialog('edit'),
                                                  },
                                                  {
                                                      label: 'Move to page',
                                                      icon: FolderInput,
                                                      run: () => setDialog('move'),
                                                      disabled: pages.length < 2,
                                                  },
                                                  {
                                                      label: 'Create bundle',
                                                      icon: Package,
                                                      run: () => setDialog('bundle'),
                                                  },
                                                  {
                                                      label: 'Remove from page',
                                                      icon: Trash2,
                                                      run: () => onDelete(group),
                                                      destructive: true,
                                                  },
                                              ]
                                            : []
                                    }
                                >
                                    <button
                                        type="button"
                                        data-offer-id={offer.id}
                                        title={label + ' #' + offer.id + (badgeCode ? ' · Badge ' + badgeCode : '')}
                                        aria-pressed={active}
                                        disabled={busy}
                                        draggable={editable}
                                        className={cn(
                                            'group relative grid min-w-0 grid-cols-1 content-start justify-items-center gap-1 rounded-lg border bg-card px-1 py-2 text-xs shadow-xs outline-none select-none focus-visible:ring-2 focus-visible:ring-ring motion-safe:transition-[background-color,border-color,scale] motion-safe:duration-150 motion-safe:ease-out motion-safe:active:scale-[.98]',
                                            editable && 'cursor-grab active:cursor-grabbing',
                                            active
                                                ? 'border-primary bg-primary/10 ring-1 ring-primary'
                                                : 'hover:border-primary/60 hover:bg-background',
                                        )}
                                        onClick={(event) => {
                                            if (event.detail && marquee.shiftPointer.current) return;
                                            if (event.shiftKey) {
                                                selectRange(anchor.current ?? offer.id, offer.id, []);
                                                return;
                                            }
                                            anchor.current = offer.id;
                                            const add =
                                                event.ctrlKey ||
                                                event.metaKey ||
                                                window.matchMedia('(pointer: coarse)').matches;
                                            onSelect(
                                                add
                                                    ? active
                                                        ? ids.filter((id) => id !== offer.id)
                                                        : [...ids, offer.id].slice(0, 100)
                                                    : active && ids.length === 1
                                                      ? []
                                                      : [offer.id],
                                            );
                                        }}
                                        onDragStart={(event) => {
                                            if (marquee.active.current || event.shiftKey || !editable) {
                                                event.preventDefault();
                                                return;
                                            }
                                            if (!active) onSelect(group);
                                            event.dataTransfer.effectAllowed = 'move';
                                            event.dataTransfer.setData(
                                                'application/x-plus-offers',
                                                JSON.stringify(group),
                                            );
                                            dragging.current = group;
                                        }}
                                        onDragOver={(event) => {
                                            if (
                                                !editable ||
                                                !dragging.current.length ||
                                                dragging.current.includes(offer.id)
                                            )
                                                return;
                                            event.preventDefault();
                                            event.dataTransfer.dropEffect = 'move';
                                            const after = dropSide(event);
                                            if (marker?.id !== offer.id || marker.after !== after)
                                                setMarker({ id: offer.id, after });
                                        }}
                                        onDragLeave={(event) => {
                                            if (
                                                !(event.relatedTarget instanceof Node) ||
                                                !event.currentTarget.contains(event.relatedTarget)
                                            )
                                                setMarker(null);
                                        }}
                                        onDragEnd={stopDrag}
                                        onDrop={(event) => {
                                            const group = dragging.current;
                                            if (!editable || !group.length || group.includes(offer.id)) return;
                                            event.preventDefault();
                                            const before = dropSide(event) ? insertBefore(index + 1) : offer.id;
                                            stopDrag();
                                            const rest = visible.filter((id) => !group.includes(id));
                                            const position =
                                                before === null || before === nextOfferId
                                                    ? rest.length
                                                    : rest.indexOf(before);
                                            rest.splice(position, 0, ...group);
                                            if (rest.some((id, i) => id !== visible[i])) onMove(page, group, before);
                                        }}
                                    >
                                        {marker?.id === offer.id && (
                                            <span
                                                className={cn(
                                                    'pointer-events-none absolute inset-y-0 z-10 w-0.5 rounded-full bg-primary',
                                                    marker.after ? '-right-1.5' : '-left-1.5',
                                                )}
                                            />
                                        )}
                                        {active && (
                                            <Check
                                                className="absolute top-1 left-1 z-10 size-4 rounded-full bg-primary p-0.5 text-primary-foreground"
                                                aria-hidden
                                            />
                                        )}
                                        {bundle ? (
                                            <Package className="absolute top-1 right-1 size-4" aria-label="Bundle" />
                                        ) : (
                                            item?.amount > 1 && (
                                                <span className="absolute top-1 right-1 z-10 rounded bg-background/90 px-1 text-[11px] font-medium">
                                                    ×{item.amount}
                                                </span>
                                            )
                                        )}
                                        <span
                                            className={cn(
                                                'flex h-12 items-center justify-center motion-safe:transition-transform motion-safe:duration-150 motion-safe:ease-out motion-safe:group-hover:-translate-y-0.5',
                                                !offer.enabled && 'opacity-55',
                                            )}
                                        >
                                            {bundle ? (
                                                previewProducts(offer.products, 2).map((product, i) => (
                                                    <ProductIcon
                                                        key={i}
                                                        product={product}
                                                        className="size-9 even:-ml-2 even:translate-y-1"
                                                    />
                                                ))
                                            ) : (
                                                <ProductIcon product={item} className="size-12" />
                                            )}
                                        </span>
                                        <span className="w-full truncate font-medium">
                                            {badgeCode && <span className="text-muted-foreground">{badgeCode} · </span>}
                                            {label}
                                        </span>
                                        {offer.enabled ? (
                                            <Price offer={offer} />
                                        ) : (
                                            <span className="text-muted-foreground">Off sale</span>
                                        )}
                                    </button>
                                </CatalogueMenu>
                            );
                        })}
                    </div>
                    <aside className="grid min-w-0 gap-3 rounded-lg border p-3" aria-label="Selection details">
                        <Preview offers={picked} />
                        {manage && ids.length > 0 && (
                            <>
                                <div className="flex justify-between gap-1">
                                    <Button
                                        variant="outline"
                                        aria-label="Move earlier"
                                        title="Move earlier"
                                        className="max-sm:min-h-11"
                                        disabled={busy || first < 1}
                                        onClick={() => onMove(page, ids, visible[first - 1])}
                                    >
                                        <ArrowLeft aria-hidden />
                                    </Button>
                                    <Button
                                        variant="ghost"
                                        className="max-sm:min-h-11"
                                        disabled={busy}
                                        onClick={() => onSelect([])}
                                    >
                                        Clear
                                    </Button>
                                    <Button
                                        variant="outline"
                                        aria-label="Move later"
                                        title="Move later"
                                        className="max-sm:min-h-11"
                                        disabled={busy || last === visible.length - 1}
                                        onClick={() => onMove(page, ids, insertBefore(last + 2))}
                                    >
                                        <ArrowRight aria-hidden />
                                    </Button>
                                </div>
                                <p className="text-center text-xs text-muted-foreground pointer-coarse:hidden">
                                    Drag to reorder or drop on another page.
                                </p>
                            </>
                        )}
                    </aside>
                </div>
            ) : null}
        </div>
    );
}
