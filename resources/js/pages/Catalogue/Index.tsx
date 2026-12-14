import { DemoPreview } from '@/demo/preview';
import { router, Link } from '@inertiajs/react';
import { useState } from 'react';
import { Choice, HotelEditor, Notice, PageLinks } from '@/components/hotel-editor';
import { NativeSelect } from '@/components/native-select';
import { PageHeader } from '@/components/page-header';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { useCan } from '@/hooks/use-can';

type Section = {
    id: number;
    caption: string;
    position: number;
    visible: boolean;
    enabled: boolean;
    parent_id: number | null;
};
type Offer = {
    id: number;
    name: string;
    credits: number;
    points: number;
    points_type: number;
    enabled: boolean;
    placements: number;
};
type Catalogue = { pages: Section[]; selected: number | null; offers: Offer[]; more: boolean };

export default function Index({
    catalogue,
    problem,
    page,
}: {
    catalogue: Catalogue | null;
    problem: string | null;
    page: number;
}) {
    const can = useCan();
    const manage = can('catalogue.manage');
    const [search, setSearch] = useState('');
    const selected = catalogue?.pages.find((item) => item.id === catalogue.selected);
    const pages =
        catalogue?.pages.filter(
            (item) => item.id === selected?.id || item.caption.toLowerCase().includes(search.toLowerCase()),
        ) ?? [];
    return (
        <>
            <PageHeader
                title="Catalogue"
                description="Organise shop pages, set prices and put furniture on sale."
                actions={catalogue && manage && <PageEditor pages={catalogue.pages} />}
            />
            {!catalogue ? (
                <Notice>{problem}</Notice>
            ) : (
                <div className="grid gap-5">
                    <section className="grid gap-4 rounded-xl border bg-card p-4 text-sm shadow-xs">
                        <div className="grid gap-3 sm:grid-cols-2">
                            <label className="grid gap-2 font-medium">
                                Find a page
                                <Input
                                    type="search"
                                    className="max-sm:h-11"
                                    placeholder="Filter by caption"
                                    value={search}
                                    onChange={(event) => setSearch(event.target.value)}
                                />
                            </label>
                            <label className="grid min-w-0 gap-2 font-medium">
                                Page
                                <NativeSelect
                                    className="max-sm:h-11"
                                    value={selected?.id ?? ''}
                                    onChange={(event) => router.get('/catalogue', { page_id: event.target.value })}
                                >
                                    <option value="" disabled>
                                        Choose a page
                                    </option>
                                    {pages.map((item) => (
                                        <option key={item.id} value={item.id}>
                                            {item.caption} (#{item.id})
                                        </option>
                                    ))}
                                </NativeSelect>
                            </label>
                        </div>
                        {selected && (
                            <div className="flex flex-wrap items-center justify-between gap-3">
                                <div className="flex flex-wrap items-center gap-2">
                                    <h2 className="font-medium wrap-anywhere">{selected.caption}</h2>
                                    <Badge variant="secondary">
                                        {!selected.enabled ? 'Disabled' : selected.visible ? 'Visible' : 'Hidden'}
                                    </Badge>
                                </div>
                                {manage && (
                                    <div className="flex flex-wrap gap-2">
                                        <PageEditor pages={catalogue.pages} current={selected} />
                                        <OfferEditor page={selected} />
                                    </div>
                                )}
                            </div>
                        )}
                    </section>
                    {catalogue.offers.length === 0 ? (
                        <Notice>
                            {selected ? 'There are no offers on this page.' : 'Choose or create a page to see offers.'}
                        </Notice>
                    ) : (
                        <div className="divide-y rounded-xl border bg-card px-4 shadow-xs">
                            {catalogue.offers.map((offer) => (
                                <div key={offer.id} className="flex min-w-0 items-center gap-3 py-4 text-sm">
                                    {import.meta.env.MODE === 'demo' && <DemoPreview name={offer.name} />}
                                    <div className="grid min-w-0 flex-1 gap-1">
                                        <span className="font-medium wrap-anywhere">
                                            {offer.name || 'Offer'} #{offer.id}{' '}
                                            {!offer.enabled && <Badge variant="secondary">Disabled</Badge>}
                                        </span>
                                        <span className="text-muted-foreground tabular-nums">
                                            {offer.credits} credits
                                            {offer.points > 0 &&
                                                ' + ' + offer.points + ' ' + currency(offer.points_type)}
                                            {offer.placements > 1 && ' · Shared by ' + offer.placements + ' pages'}
                                        </span>
                                    </div>
                                    {manage && selected && <OfferEditor page={selected} offer={offer} />}
                                </div>
                            ))}
                        </div>
                    )}
                    <PageLinks
                        page={page}
                        more={catalogue.more}
                        url={(value) => '/catalogue?page_id=' + catalogue.selected + '&page=' + value}
                    />
                </div>
            )}
        </>
    );
}

function currency(id: number) {
    if (id === 0) return 'duckets';
    if (id === 5) return 'diamonds';
    return 'points (type ' + id + ')';
}

function PageEditor({ pages, current }: { pages: Section[]; current?: Section }) {
    const title = current ? 'Edit page' : 'Add page';
    return (
        <HotelEditor
            trigger={title}
            title={title}
            edit={!!current}
            action={current ? '/catalogue/pages/' + current.id : '/catalogue/pages'}
            description="Lower positions appear first. Hiding a page removes it from navigation. It does not disable purchases."
        >
            <label className="grid gap-1.5">
                Caption
                <Input name="caption" required maxLength={128} defaultValue={current?.caption} />
            </label>
            {!current && (
                <label className="grid gap-1.5">
                    Parent page
                    <NativeSelect name="parent_id">
                        <option value="">Top level</option>
                        {pages.map((item) => (
                            <option key={item.id} value={item.id}>
                                {item.caption} (#{item.id})
                            </option>
                        ))}
                    </NativeSelect>
                </label>
            )}
            <label className="grid gap-1.5">
                Position
                <Input name="position" type="number" required defaultValue={current?.position ?? 0} />
            </label>
            <Choice name="visible" label="Visible in the shop" checked={current?.visible ?? false} />
        </HotelEditor>
    );
}

function OfferEditor({ page, offer }: { page: Section; offer?: Offer }) {
    const can = useCan();
    return (
        <HotelEditor
            trigger={offer ? 'Edit offer' : 'Add offer'}
            title={offer ? 'Edit ' + offer.name : 'Add an offer to ' + page.caption}
            edit={!!offer}
            action={offer ? '/catalogue/offers/' + offer.id : '/catalogue/offers'}
            description={
                offer
                    ? 'Price and availability apply to all ' + offer.placements + ' page placements.'
                    : 'Choose an existing furniture ID and a price. Set both prices to zero to give it away.'
            }
        >
            {!offer && (
                <>
                    <input type="hidden" name="page_id" value={page.id} />
                    <label className="grid gap-1.5">
                        Furniture ID
                        <Input type="number" name="furniture_id" min={1} required />
                    </label>
                    {import.meta.env.MODE === 'demo' ? (
                        <p className="text-sm text-muted-foreground">Use an ID from Furniture in this tab.</p>
                    ) : (
                        can('furniture.view') && (
                            <Link href="/furniture" target="_blank" rel="noopener" className="text-primary underline">
                                Look up furniture in a new tab
                            </Link>
                        )
                    )}
                    <label className="grid gap-1.5">
                        Quantity
                        <Input type="number" name="amount" min={1} max={1000} defaultValue={1} required />
                    </label>
                </>
            )}
            <div className="grid grid-cols-2 gap-3">
                <label className="grid gap-1.5">
                    Credits
                    <Input
                        name="credits"
                        type="number"
                        min={0}
                        max={1000000}
                        defaultValue={offer?.credits ?? 0}
                        required
                    />
                </label>
                <label className="grid gap-1.5">
                    Points
                    <Input
                        name="points"
                        type="number"
                        min={0}
                        max={1000000}
                        defaultValue={offer?.points ?? 0}
                        required
                    />
                </label>
            </div>
            <label className="grid gap-1.5">
                Points currency
                <NativeSelect name="points_type" defaultValue={offer?.points_type ?? 0}>
                    {[...new Set([0, 5, 7, 101, 103, 1001, offer?.points_type ?? 0])].map((id) => (
                        <option key={id} value={id}>
                            {currency(id)}
                        </option>
                    ))}
                </NativeSelect>
            </label>
            <Choice name="enabled" label="Available to buy" checked={offer?.enabled ?? false} />
        </HotelEditor>
    );
}
