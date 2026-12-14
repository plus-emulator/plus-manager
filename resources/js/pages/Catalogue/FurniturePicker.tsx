import { Check, Search, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { FurniIcon } from './Icons';
import type { Offer, Product } from './types';

type Furniture = { id: number; item_name: string; public_name: string | null };
type Line = Furniture & { amount: number | '' };

function isStandardFurniture(product: Product): product is Product & { furniture_id: number; item_name: string } {
    return Boolean(product.furniture_id && product.item_name && product.kind === 'furni' && !product.extra_param);
}

function fromSelection(offers: Offer[]) {
    const lines = new Map<number, Line>();
    for (const product of offers.flatMap((offer) => offer.products)) {
        if (!isStandardFurniture(product)) continue;
        const { furniture_id: id, item_name, public_name, amount } = product;
        lines.set(id, { id, item_name, public_name, amount: Number(lines.get(id)?.amount ?? 0) + amount });
    }
    return [...lines.values()];
}

export function FurniturePicker({ bundle, offers }: { bundle: boolean; offers: Offer[] }) {
    const [lines, setLines] = useState<Line[]>(() => (bundle ? fromSelection(offers) : []));
    const excluded =
        bundle && offers.some((offer) => !offer.products.length || !offer.products.every(isStandardFurniture));
    const [query, setQuery] = useState('');
    const [results, setResults] = useState<Furniture[] | null>(null);
    const [failed, setFailed] = useState(false);
    const total = lines.reduce((sum, line) => sum + Number(line.amount), 0);
    const invalid =
        bundle && lines.length < 2
            ? 'Pick at least two different items.'
            : lines.length > 20
              ? 'Choose up to 20 different items.'
              : total > 1000
                ? 'Reduce the total to 1,000 items or fewer.'
                : !lines.length
                  ? 'Pick a furniture item.'
                  : '';

    useEffect(() => {
        const controller = new AbortController();
        const timer = setTimeout(
            async () => {
                try {
                    const response = await fetch('/catalogue/furniture?q=' + encodeURIComponent(query.trim()), {
                        signal: controller.signal,
                        headers: { Accept: 'application/json' },
                    });
                    if (!response.ok) throw new Error();
                    const data = await response.json();
                    if (data.error || !Array.isArray(data.items)) throw new Error();
                    if (!controller.signal.aborted) setResults(data.items);
                } catch {
                    if (!controller.signal.aborted) setFailed(true);
                }
            },
            query ? 160 : 0,
        );
        return () => {
            clearTimeout(timer);
            controller.abort();
        };
    }, [query]);

    return (
        <div className="grid min-w-0 gap-2">
            {excluded && (
                <p role="status">
                    Only standard furniture from your selection is included. Check the contents before saving.
                </p>
            )}
            {bundle && (
                <input
                    type="hidden"
                    name="products"
                    value={JSON.stringify(lines.map(({ id, amount }) => ({ furniture_id: id, amount })))}
                />
            )}
            <label className="relative block">
                <Search
                    className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
                    aria-hidden
                />
                <Input
                    aria-label="Find furniture by name or ID"
                    type="search"
                    maxLength={100}
                    className="pl-8"
                    placeholder="Find furniture by name or ID"
                    ref={(input) => {
                        input?.setCustomValidity(invalid);
                    }}
                    value={query}
                    onKeyDown={(event) => {
                        if (event.key === 'Enter') event.preventDefault();
                    }}
                    onChange={(event) => {
                        setQuery(event.target.value);
                        setResults(null);
                        setFailed(false);
                    }}
                />
            </label>
            <div className="grid h-40 grid-cols-2 content-start gap-1 overflow-y-auto overscroll-contain rounded-lg border bg-muted/30 p-1 sm:grid-cols-3">
                {results?.map((item) => {
                    const chosen = lines.some((line) => line.id === item.id);
                    return (
                        <button
                            key={item.id}
                            type="button"
                            title={item.item_name + ' #' + item.id}
                            aria-pressed={chosen}
                            disabled={!chosen && bundle && lines.length >= 20}
                            className="relative grid h-18 min-w-0 grid-cols-1 justify-items-center rounded-md border border-transparent p-1 outline-none transition-colors duration-100 hover:bg-muted focus-visible:border-ring disabled:opacity-40 aria-pressed:border-primary aria-pressed:bg-primary/10"
                            onClick={() => {
                                if (chosen) setLines(lines.filter((line) => line.id !== item.id));
                                else setLines([...(bundle ? lines : []), { ...item, amount: 1 }]);
                            }}
                        >
                            {chosen && <Check className="absolute top-1 right-1 size-4 text-primary" aria-hidden />}
                            <FurniIcon name={item.item_name} className="size-10" />
                            <span className="w-full truncate text-xs">{item.public_name || item.item_name}</span>
                            <span className="sr-only">#{item.id}</span>
                        </button>
                    );
                })}
                {(!results || results.length === 0) && (
                    <p className="col-span-full p-3 text-center text-muted-foreground" role="status">
                        {failed
                            ? 'Could not load furniture. Try a new search.'
                            : !results
                              ? 'Searching...'
                              : 'No furniture matches this search.'}
                    </p>
                )}
            </div>
            {bundle && (
                <p className="text-xs text-muted-foreground tabular-nums" role="status">
                    {lines.length} of 20 types · {total} of 1,000 items
                </p>
            )}
            {invalid && <p className="text-xs text-muted-foreground">{invalid}</p>}
            {lines.length > 0 && (
                <div className="max-h-44 divide-y overflow-y-auto overscroll-contain rounded-lg border px-2">
                    {lines.map((line) => {
                        const name = line.public_name || line.item_name;
                        return (
                            <div key={line.id} className="flex items-center gap-2 py-2">
                                {!bundle && <input type="hidden" name="furniture_id" value={line.id} />}
                                <FurniIcon name={line.item_name} className="size-8 shrink-0" />
                                <div className="min-w-0 flex-1">
                                    <p className="truncate font-medium" title={name}>
                                        {name}
                                    </p>
                                    <p className="truncate text-xs text-muted-foreground">
                                        #{line.id} · {line.item_name}
                                    </p>
                                </div>
                                <Input
                                    className="w-19"
                                    type="number"
                                    min={1}
                                    max={1000}
                                    required
                                    aria-label={'Quantity of ' + name}
                                    name={bundle ? undefined : 'amount'}
                                    value={line.amount}
                                    onChange={(event) => {
                                        const amount = event.target.value;
                                        setLines(
                                            lines.map((item) =>
                                                item.id === line.id
                                                    ? { ...item, amount: amount === '' ? '' : Number(amount) }
                                                    : item,
                                            ),
                                        );
                                    }}
                                />
                                <Button
                                    type="button"
                                    variant="ghost"
                                    size="icon"
                                    className="max-sm:size-11"
                                    aria-label={'Remove ' + name}
                                    onClick={() => setLines(lines.filter((item) => item.id !== line.id))}
                                >
                                    <X />
                                </Button>
                            </div>
                        );
                    })}
                </div>
            )}
        </div>
    );
}
