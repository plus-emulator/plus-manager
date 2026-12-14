import { FolderInput } from 'lucide-react';
import { useState } from 'react';
import { HotelEditor, type EditorDialog } from '@/components/hotel-editor';
import { NativeSelect } from '@/components/native-select';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { FurniturePicker } from './FurniturePicker';
import { PageIcon } from './Icons';
import type { Offer, Page } from './types';

export function currency(id: number) {
    if (id === 0) return 'duckets';
    if (id === 5) return 'diamonds';
    return 'points (type ' + id + ')';
}

function PriceFields({ offers }: { offers: Offer[] }) {
    function shared<K extends 'credits' | 'points' | 'points_type' | 'enabled'>(key: K, fallback: Offer[K]) {
        if (!offers.length) return fallback;
        return offers.every((offer) => offer[key] === offers[0][key]) ? offers[0][key] : '';
    }
    const available = shared('enabled', false);
    const sharedCount = offers.filter((offer) => offer.placements > 1).length;
    return (
        <>
            <div className="grid grid-cols-2 gap-3">
                {(['credits', 'points'] as const).map((field) => (
                    <label className="grid gap-1.5" key={field}>
                        {field === 'credits' ? 'Credits' : 'Points'}
                        <Input
                            name={field}
                            type="number"
                            min={0}
                            max={1000000}
                            placeholder="Mixed"
                            defaultValue={shared(field, 0)}
                            required
                        />
                    </label>
                ))}
                <label className="grid gap-1.5">
                    Points currency
                    <NativeSelect
                        className="max-sm:h-11"
                        name="points_type"
                        required
                        defaultValue={shared('points_type', 0)}
                    >
                        <option value="" disabled>
                            Mixed
                        </option>
                        {[...new Set([0, 5, 7, 101, 103, 1001, ...offers.map((offer) => offer.points_type)])].map(
                            (id) => (
                                <option key={id} value={id}>
                                    {currency(id)}
                                </option>
                            ),
                        )}
                    </NativeSelect>
                </label>
                <label className="grid gap-1.5">
                    Available to buy
                    <NativeSelect
                        className="max-sm:h-11"
                        name="enabled"
                        required
                        defaultValue={available === '' ? '' : Number(available)}
                    >
                        <option value="" disabled>
                            Mixed
                        </option>
                        <option value="1">Yes</option>
                        <option value="0">No</option>
                    </NativeSelect>
                </label>
            </div>
            <p className="text-xs text-muted-foreground">Set both prices to zero to make the offer free.</p>
            {(sharedCount > 0 || offers.length > 1) && (
                <label className="flex items-start gap-3 rounded-lg border p-3">
                    <Checkbox required className="mt-0.5" />
                    <span>
                        {offers.length === 1
                            ? 'Apply these changes on all ' + offers[0].placements + ' pages.'
                            : 'Apply the same price and availability to all ' + offers.length + ' offers.'}
                        {offers.length > 1 &&
                            sharedCount > 0 &&
                            ' This also changes ' + sharedCount + ' shared offers on other pages.'}
                    </span>
                </label>
            )}
        </>
    );
}

export function OfferEditors({
    dialogFor,
    page,
    offers,
    busy,
    onSaved,
}: {
    page: Page;
    offers: Offer[];
    busy: boolean;
    dialogFor: (kind: 'edit' | 'bundle') => EditorDialog;
    onSaved: () => void;
}) {
    const single = offers.length === 1;
    return (
        <>
            {page.offer_count > 0 && (
                <HotelEditor
                    dialog={dialogFor('edit')}
                    trigger="Edit"
                    title={single ? 'Edit offer #' + offers[0].id : 'Edit ' + offers.length + ' offers'}
                    description={
                        single
                            ? offers[0].name
                            : 'Choose one price and availability for every selected offer. Fill in any mixed values.'
                    }
                    action={single ? '/catalogue/offers/' + offers[0].id : '/catalogue/prices'}
                    edit={single}
                    onSaved={onSaved}
                    disabled={busy || !offers.length}
                >
                    {!single && (
                        <>
                            <input type="hidden" name="page_id" value={page.id} />
                            <input
                                type="hidden"
                                name="offer_ids"
                                value={JSON.stringify(offers.map((offer) => offer.id))}
                            />
                        </>
                    )}
                    <PriceFields offers={offers} />
                </HotelEditor>
            )}
            <HotelEditor
                dialog={dialogFor('bundle')}
                trigger="Bundle"
                title="Create bundle"
                description={
                    'Sell 2 to 20 types of furniture together on ' +
                    page.caption +
                    '. The original offers stay in place.'
                }
                action="/catalogue/bundles"
                submit="Create bundle"
                onSaved={onSaved}
                disabled={busy}
            >
                <input type="hidden" name="page_id" value={page.id} />
                <label className="grid gap-1.5">
                    Bundle name
                    <Input name="name" required maxLength={64} pattern=".*\S.*" />
                </label>
                <FurniturePicker bundle offers={offers} />
                <PriceFields offers={[]} />
            </HotelEditor>
            <HotelEditor
                trigger="Add offer"
                title="Add offer"
                description={'Choose furniture to sell on ' + page.caption + '.'}
                action="/catalogue/offers"
                submit="Add offer"
                onSaved={onSaved}
                disabled={busy}
            >
                <input type="hidden" name="page_id" value={page.id} />
                <FurniturePicker bundle={false} offers={[]} />
                <PriceFields offers={[]} />
            </HotelEditor>
        </>
    );
}

type DestinationProps = {
    pages: Page[];
    page: Page;
    move: (target: Page) => void;
};

function Destinations({ pages, page, move }: DestinationProps) {
    const [query, setQuery] = useState('');
    const parentNames = new Map(pages.map((target) => [target.id, target.caption]));
    const filtered = pages.filter(
        (target) =>
            target.id !== page.id &&
            (target.caption + ' #' + target.id).toLowerCase().includes(query.trim().toLowerCase()),
    );
    return (
        <>
            <Input
                type="search"
                aria-label="Find a page"
                placeholder="Page name or ID"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
            />
            <div className="grid max-h-[50dvh] grid-cols-1 content-start gap-0.5 overflow-y-auto overscroll-contain">
                {filtered.map((target) => (
                    <DialogClose
                        key={target.id}
                        render={<Button variant="ghost" className="h-11 min-w-0 justify-start gap-3" />}
                        onClick={() => move(target)}
                    >
                        <PageIcon icon={target.icon} />
                        <span className="grid min-w-0 flex-1 text-left">
                            <span className="truncate">{target.caption}</span>
                            {target.parent_id !== null && (
                                <span className="truncate text-xs text-muted-foreground">
                                    {parentNames.get(target.parent_id)}
                                </span>
                            )}
                        </span>
                        <span className="text-xs text-muted-foreground">#{target.id}</span>
                    </DialogClose>
                ))}
                {!filtered.length && <p className="p-3 text-center text-muted-foreground">No matching pages</p>}
            </div>
        </>
    );
}

export function MoveOffers({
    disabled,
    dialog,
    ...props
}: DestinationProps & { disabled: boolean; dialog: EditorDialog }) {
    return (
        <Dialog {...dialog}>
            <DialogTrigger
                render={
                    <Button
                        variant="outline"
                        className="max-sm:min-h-11"
                        disabled={disabled || props.pages.length < 2}
                    />
                }
            >
                <FolderInput aria-hidden /> Move
            </DialogTrigger>
            <DialogContent className="grid-rows-[auto_auto_minmax(4rem,1fr)]">
                <DialogHeader>
                    <DialogTitle>Move to another page</DialogTitle>
                    <DialogDescription>
                        Pick a destination to review the move from {props.page.caption}.
                    </DialogDescription>
                </DialogHeader>
                <Destinations {...props} />
            </DialogContent>
        </Dialog>
    );
}
