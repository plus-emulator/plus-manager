import { DemoPreview } from '@/demo/preview';
import { Form, Link } from '@inertiajs/react';
import { useState } from 'react';
import { FurniturePreview } from '@/components/asset-preview';
import { Choice, HotelEditor, Notice, PageLinks } from '@/components/hotel-editor';
import { PageHeader } from '@/components/page-header';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Input } from '@/components/ui/input';
import { useCan } from '@/hooks/use-can';

type Item = {
    id: number;
    item_name: string;
    icon: string | null;
    name: string;
    description: string;
    kind: string;
    sprite_id: number;
    width: number;
    length: number;
    allow_trade: boolean;
    allow_gift: boolean;
};
type Suggestion = { name: string; icon: string | null; label: string; installed: boolean };
type Props = {
    items: Item[] | null;
    suggestions: { items: Suggestion[]; more: boolean } | null;
    problem: string | null;
    page: number;
    search: string;
    remote: boolean;
    token: boolean;
    files: boolean;
    converter: boolean;
};

export default function Index({ items, suggestions, problem, page, search, remote, token, files, converter }: Props) {
    const can = useCan();
    const manage = can('furniture.manage');
    const next = (value: number) =>
        '/furniture?' + new URLSearchParams({ page: String(value), search, source: remote ? 'habboassets' : 'local' });
    return (
        <>
            <PageHeader
                title="Furniture"
                description="Manage the furniture players see in the hotel. Add a catalogue offer to sell an item."
                actions={
                    import.meta.env.MODE !== 'demo' && manage && files && !remote && <Upload converter={converter} />
                }
            />
            <div className="grid gap-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="flex gap-1 rounded-lg bg-muted p-1">
                        <Button
                            variant={remote ? 'ghost' : 'outline'}
                            nativeButton={false}
                            render={<Link href="/furniture" />}
                        >
                            Installed
                        </Button>
                        <Button
                            variant={remote ? 'outline' : 'ghost'}
                            nativeButton={false}
                            render={<Link href="/furniture?source=habboassets" />}
                        >
                            HabboAssets
                        </Button>
                    </div>
                    <Form key={String(remote) + search} action="/furniture" method="get" className="flex min-w-0 gap-2">
                        {remote && <input type="hidden" name="source" value="habboassets" />}
                        <Input
                            className="max-sm:h-11"
                            type="search"
                            name="search"
                            aria-label="Find furniture"
                            maxLength={70}
                            placeholder={remote && !token ? 'Filter this feed' : 'Name or class'}
                            defaultValue={search}
                        />
                        <Button className="max-sm:h-11" type="submit" variant="outline">
                            Search
                        </Button>
                    </Form>
                </div>
                {problem ? (
                    <Notice>{problem}</Notice>
                ) : (
                    <>
                        {manage && !files && <Notice>Set HOTEL_FILES_PATH to enable new uploads and imports.</Notice>}
                        {remote && !token && (
                            <p className="text-sm text-muted-foreground">
                                Showing the latest changes. Set HABBOASSETS_TOKEN to search the full archive.
                            </p>
                        )}
                        {remote && !converter && <Notice>Set HAB_CONVERTER to import Nitro files.</Notice>}
                        {suggestions && (
                            <Sync
                                key={page + search}
                                suggestions={suggestions.items}
                                manage={manage && files && converter}
                            />
                        )}
                        {items && <Installed items={items.slice(0, 40)} manage={manage} />}
                        <PageLinks
                            page={page}
                            more={remote ? !!suggestions?.more : (items?.length ?? 0) > 40}
                            url={next}
                        />
                    </>
                )}
            </div>
        </>
    );
}

function Placement() {
    return <Choice checked={false} name="wall" label="Placement" yes="Wall" no="Floor" />;
}

function Upload({ converter }: { converter: boolean }) {
    return (
        <HotelEditor
            title="Upload furniture"
            trigger="Upload"
            action="/furniture"
            description="Use a bundle named after the furniture class. New items start with trading and gifting off."
            submit="Upload"
        >
            <label className="grid gap-1.5">
                Bundle (16 MB maximum)
                <Input name="bundle" type="file" accept={converter ? '.nitro,.hab' : '.hab'} required />
            </label>
            <label className="grid gap-1.5">
                Display name
                <Input name="name" required maxLength={56} />
            </label>
            <Placement />
        </HotelEditor>
    );
}

function Installed({ items, manage }: { items: Item[]; manage: boolean }) {
    if (!items.length) return <Notice>No furniture matches your search.</Notice>;
    return (
        <div className="divide-y rounded-xl border bg-card px-4 shadow-xs">
            {items.map((item) => (
                <div key={item.id} className="flex min-w-0 items-center gap-3 py-4 text-sm">
                    {import.meta.env.MODE === 'demo' ? (
                        <DemoPreview name={item.item_name} />
                    ) : (
                        <FurniturePreview name={item.item_name} icon={item.icon} />
                    )}
                    <div className="grid min-w-0 flex-1 gap-1">
                        <span className="font-medium wrap-anywhere">
                            {item.name || item.item_name} <Badge variant="secondary">#{item.id}</Badge>
                        </span>
                        <span className="text-xs wrap-anywhere text-muted-foreground">
                            {item.item_name} · {item.kind === 's' ? 'Floor' : 'Wall'} · {item.width} × {item.length} ·
                            Sprite {item.sprite_id}
                        </span>
                    </div>
                    {manage && (
                        <HotelEditor
                            edit
                            trigger="Edit"
                            title="Edit furniture"
                            action={'/furniture/' + item.id}
                            description={'Changes affect every copy of ' + item.item_name + ' in the hotel.'}
                        >
                            <label className="grid gap-1.5">
                                Name
                                <Input name="name" required maxLength={56} defaultValue={item.name} />
                            </label>
                            <label className="grid gap-1.5">
                                Description
                                <Input name="description" maxLength={1024} defaultValue={item.description} />
                            </label>
                            <Choice name="allow_trade" label="Can players trade it?" checked={item.allow_trade} />
                            <Choice
                                name="allow_gift"
                                label="Can players send it as a gift?"
                                checked={item.allow_gift}
                            />
                        </HotelEditor>
                    )}
                </div>
            ))}
        </div>
    );
}

function Sync({ suggestions, manage }: { suggestions: Suggestion[]; manage: boolean }) {
    const [selected, setSelected] = useState<string[]>([]);
    const available = suggestions.filter((item) => !item.installed).slice(0, 25);
    if (!suggestions.length) return <Notice>No items on this feed page match the search.</Notice>;
    return (
        <div className="grid gap-3">
            {manage && (
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <Button
                        variant="outline"
                        disabled={!available.length}
                        onClick={() => setSelected(selected.length ? [] : available.map((item) => item.name))}
                    >
                        {selected.length ? 'Clear selection' : 'Select first ' + available.length}
                    </Button>
                    <HotelEditor
                        title="Import furniture"
                        trigger={'Sync selected (' + selected.length + ')'}
                        disabled={!selected.length}
                        action="/furniture/imports"
                        submit="Import"
                        onSaved={() => setSelected([])}
                        description="Choose items of the same placement. The latest bundles get new sprite IDs and standard behaviour. Existing items stay unchanged."
                    >
                        <input type="hidden" name="selection" value={selected.join(',')} />
                        <Placement />
                        <ul className="grid gap-1 text-sm">
                            {selected.map((name) => (
                                <li key={name}>{name}</li>
                            ))}
                        </ul>
                    </HotelEditor>
                </div>
            )}
            <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
                {suggestions.map((item) => (
                    <div
                        key={item.name}
                        className="flex min-w-0 items-center gap-3 rounded-xl border bg-card p-4 text-sm shadow-xs has-[[data-checked]]:border-primary"
                    >
                        {import.meta.env.MODE === 'demo' ? (
                            <DemoPreview name={item.name} />
                        ) : (
                            <FurniturePreview name={item.name} icon={item.icon} />
                        )}
                        <label className="flex min-w-0 flex-1 items-center gap-3">
                            {manage && (
                                <Checkbox
                                    checked={selected.includes(item.name)}
                                    disabled={
                                        item.installed || (selected.length >= 25 && !selected.includes(item.name))
                                    }
                                    onCheckedChange={(on) =>
                                        setSelected((current) =>
                                            on ? [...current, item.name] : current.filter((id) => id !== item.name),
                                        )
                                    }
                                />
                            )}
                            <span className="grid min-w-0 gap-1 wrap-anywhere">
                                <span className="font-medium">{item.label}</span>
                                <span className="text-xs text-muted-foreground">{item.name}</span>
                            </span>
                            {item.installed && (
                                <Badge variant="secondary" className="ml-auto">
                                    Installed
                                </Badge>
                            )}
                        </label>
                    </div>
                ))}
            </div>
        </div>
    );
}
