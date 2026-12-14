import { cn } from 'cn';
import { Check, ImagePlus, Pencil, ShieldCheck, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { NativeSelect } from '@/components/native-select';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogContent,
    DialogHeader,
    DialogTitle,
    DialogDescription,
    DialogTrigger,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { PageIcon, PageBanner } from './Icons';
import type { Page } from './types';

type Role = { key: string; name: string; granted_to: string[] };
type Art = { icons: number[]; images: string[] };
const slots = ['header', 'teaser', 'secondary'] as const;
type Slot = (typeof slots)[number] | 'icon';
const labels = { icon: 'Page icon', header: 'Header', teaser: 'Teaser', secondary: 'Extra image' };

function useOptions<T>(resource: 'artwork' | 'roles') {
    const [options, setOptions] = useState<T | null>();
    const [attempt, setAttempt] = useState(0);
    useEffect(() => {
        const request = new AbortController();
        fetch('/catalogue/' + resource, { signal: request.signal, headers: { Accept: 'application/json' } })
            .then(async (response) => {
                if (!response.ok) throw new Error();
                const result = await response.json();
                if (result.error) throw new Error();
                if (!request.signal.aborted) setOptions(result);
            })
            .catch(() => {
                if (!request.signal.aborted) setOptions(null);
            });
        return () => request.abort();
    }, [resource, attempt]);
    return {
        options,
        retry: () => {
            setOptions(undefined);
            setAttempt((value) => value + 1);
        },
    };
}

export function PageAccess({ permission, creating }: { permission: string | null; creating: boolean }) {
    const { options, retry } = useOptions<{ roles: Role[] }>('roles');
    const [choice, setChoice] = useState<string>();
    const original = permission ?? 'everyone';
    const value = choice ?? original;
    const role = options?.roles.find((option) => option.key === value);
    return (
        <div className="grid gap-1.5">
            <label className="grid gap-1.5">
                <span className="flex items-center gap-1.5">
                    <ShieldCheck className="size-4 text-muted-foreground" />
                    Minimum role
                </span>
                <NativeSelect
                    className="max-sm:h-11"
                    value={value}
                    disabled={!options}
                    onChange={(event) => setChoice(event.target.value)}
                >
                    <option value="everyone">Everyone</option>
                    {permission && !options?.roles.some((option) => option.key === permission) && (
                        <option value={permission}>{permission}</option>
                    )}
                    {options?.roles.map((option) => (
                        <option key={option.key} value={option.key}>
                            {option.name}
                        </option>
                    ))}
                </NativeSelect>
            </label>
            {choice !== undefined && choice !== original && <input type="hidden" name="minimum_role" value={choice} />}
            <div className="text-xs leading-relaxed text-muted-foreground" aria-live="polite">
                {options === null ? (
                    <>
                        Could not load roles.{' '}
                        <button className="underline" type="button" onClick={retry}>
                            Try again
                        </button>
                    </>
                ) : !options ? (
                    'Loading roles…'
                ) : role ? (
                    'Allowed roles include ' + role.granted_to.join(', ') + '.'
                ) : value === 'everyone' ? (
                    'No role required. Other limits still apply.'
                ) : (
                    'This page uses a custom permission.'
                )}
                {!creating && ' Subpages keep their own access rules.'}
            </div>
        </div>
    );
}

function Gallery({ slot, selected, onPick }: { slot: Slot; selected: string; onPick: (name: string) => void }) {
    const { options, retry } = useOptions<Art>('artwork');
    const [query, setQuery] = useState('');
    const [limit, setLimit] = useState(48);
    const icon = slot === 'icon';
    const names = icon ? options?.icons.map(String) : options?.images;
    const terms = query.toLowerCase().replace(/^#/, '').split(/\s+/);
    const matches = names?.filter((name) => terms.every((term) => name.toLowerCase().includes(term))) ?? [];
    if (!icon && !query)
        matches.sort((a, b) => Number(b.toLowerCase().includes(slot)) - Number(a.toLowerCase().includes(slot)));
    return (
        <>
            <DialogHeader>
                <DialogTitle>Choose {labels[slot].toLowerCase()}</DialogTitle>
                <DialogDescription>Pick an image to preview it before saving the page.</DialogDescription>
            </DialogHeader>
            <div className="flex items-center gap-2">
                <Input
                    aria-label="Search artwork"
                    placeholder={icon ? 'Find icon by number' : 'Search by image name'}
                    type="search"
                    value={query}
                    onChange={(event) => {
                        setQuery(event.target.value);
                        setLimit(48);
                    }}
                />
                <span className="shrink-0 text-xs text-muted-foreground tabular-nums" role="status">
                    {options ? matches.length : '…'}
                </span>
            </div>
            <div
                key={query}
                className={cn(
                    'grid min-h-0 content-start gap-2 overflow-auto overscroll-contain p-1',
                    icon ? 'grid-cols-[repeat(auto-fill,minmax(3.5rem,1fr))]' : 'grid-cols-2 sm:grid-cols-3',
                )}
            >
                {options === null ? (
                    <Button className="col-span-full" variant="outline" type="button" onClick={retry}>
                        Retry loading artwork
                    </Button>
                ) : !options ? (
                    <p className="col-span-full">Loading artwork…</p>
                ) : !matches.length ? (
                    <p className="col-span-full text-muted-foreground">No matching artwork.</p>
                ) : (
                    matches.slice(0, limit).map((name) => (
                        <button
                            type="button"
                            key={name}
                            title={name}
                            aria-label={icon ? 'Icon ' + name : name}
                            aria-pressed={name === selected}
                            className="relative grid min-w-0 grid-cols-1 place-items-center gap-1 rounded-lg border bg-muted/30 p-2 text-xs hover:border-primary focus-visible:ring-2 focus-visible:ring-ring aria-pressed:border-primary aria-pressed:bg-primary/10 motion-safe:transition-colors motion-safe:duration-150"
                            onClick={() => onPick(name)}
                        >
                            {name === selected && <Check className="absolute top-1 right-1 size-3 text-primary" />}
                            {icon ? (
                                <PageIcon icon={Number(name)} />
                            ) : (
                                <div className="grid h-20 w-full place-items-center">
                                    <PageBanner name={name} />
                                </div>
                            )}
                            <span className="max-w-full truncate">{icon ? '#' + name : name}</span>
                        </button>
                    ))
                )}
                {matches.length > limit && (
                    <Button
                        type="button"
                        variant="outline"
                        className="col-span-full min-h-10"
                        onClick={() => setLimit(limit + 48)}
                    >
                        Show more
                    </Button>
                )}
            </div>
        </>
    );
}

function ArtworkField({ slot, value, set }: { slot: Slot; value: string; set: (value: string) => void }) {
    const [open, setOpen] = useState(false);
    return (
        <div className="grid min-w-0 gap-1.5">
            <div className="flex h-6 items-center justify-between">
                {labels[slot]}
                {value && (
                    <Button
                        size="icon-xs"
                        type="button"
                        variant="ghost"
                        aria-label={'Clear ' + labels[slot].toLowerCase()}
                        onClick={() => set('')}
                    >
                        <X />
                    </Button>
                )}
            </div>
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogTrigger
                    render={
                        <button
                            type="button"
                            aria-label={'Choose ' + labels[slot].toLowerCase()}
                            title={value || labels[slot]}
                            className="group relative grid h-24 min-w-0 grid-cols-1 grid-rows-[1fr_auto] place-items-center rounded-lg border bg-muted/25 px-2 py-1 hover:border-primary motion-safe:transition-colors motion-safe:duration-150"
                        />
                    }
                >
                    {value ? (
                        slot === 'icon' ? (
                            <PageIcon icon={Number(value)} />
                        ) : (
                            <PageBanner name={value} />
                        )
                    ) : (
                        <ImagePlus className="size-5 text-muted-foreground" />
                    )}
                    <span className="max-w-full truncate text-xs text-muted-foreground">
                        {value ? (slot === 'icon' ? '#' + value : value) : 'Choose'}
                    </span>
                    {value && (
                        <Pencil className="absolute top-2 right-2 size-3 text-muted-foreground group-hover:text-primary" />
                    )}
                </DialogTrigger>
                <DialogContent className="h-[min(42rem,90dvh)] grid-rows-[auto_auto_minmax(0,1fr)] sm:max-w-2xl">
                    <Gallery
                        slot={slot}
                        selected={value}
                        onPick={(name) => {
                            set(name);
                            setOpen(false);
                        }}
                    />
                </DialogContent>
            </Dialog>
        </div>
    );
}

export function PageDesign({ page }: { page?: Page }) {
    const [icon, setIcon] = useState(page?.icon ?? 0);
    const [images, setImages] = useState(() => slots.map((slot) => page?.[slot] ?? ''));
    const changes = Object.fromEntries(
        images.flatMap((image, index) => (image === (page?.[slots[index]] ?? '') ? [] : [[index, image]])),
    );
    const field = (slot: (typeof slots)[number], index: number) => (
        <ArtworkField
            key={slot}
            slot={slot}
            value={images[index]}
            set={(value) => setImages(images.map((old, i) => (i === index ? value : old)))}
        />
    );
    return (
        <div className="grid gap-3 border-t pt-3">
            {icon !== (page?.icon ?? 0) && <input type="hidden" name="icon" value={icon} />}
            {!!Object.keys(changes).length && (
                <input type="hidden" name="image_changes" value={JSON.stringify(changes)} />
            )}
            <div className="grid grid-cols-[6rem_minmax(0,1fr)] gap-3">
                <ArtworkField slot="icon" value={icon ? String(icon) : ''} set={(value) => setIcon(Number(value))} />
                {field('header', 0)}
            </div>
            <details open={!!page?.teaser || !!page?.secondary}>
                <summary className="cursor-pointer text-sm text-muted-foreground hover:text-foreground">
                    More page images
                </summary>
                <div className="mt-2 grid grid-cols-2 gap-3">
                    {field('teaser', 1)}
                    {field('secondary', 2)}
                </div>
            </details>
        </div>
    );
}
