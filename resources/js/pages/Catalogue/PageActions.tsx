import { Form } from '@inertiajs/react';
import { useState } from 'react';
import { Choice } from '@/components/hotel-editor';
import { NativeSelect } from '@/components/native-select';
import { Button } from '@/components/ui/button';
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { PageAccess, PageDesign } from './PageDesign';
import { ProductIcon } from './Icons';
import type { Page, Offer } from './types';

export type Action =
    | { kind: 'create'; parent: number | null }
    | { kind: 'edit' | 'move' | 'delete' | 'sort'; page: Page }
    | { kind: 'transfer'; page: Page; target: Page; offers: Offer[] }
    | { kind: 'remove'; page: Page; offers: Offer[] };

export function pagePath(pages: Page[], id: number | null) {
    const path: Page[] = [];
    const seen = new Set<number>();
    while (id !== null && !seen.has(id)) {
        const node = pages.find((item) => item.id === id);
        if (!node) break;
        path.unshift(node);
        seen.add(id);
        id = node.parent_id;
    }
    return path;
}

function Destination({ pages, current, initial }: { pages: Page[]; current?: Page; initial: number | null }) {
    const [parent, setParent] = useState(initial);
    const excluded = new Set(current ? [current.id] : []);
    if (current) {
        const children = new Map<number, number[]>();
        for (const page of pages) {
            if (page.parent_id === null) continue;
            const group = children.get(page.parent_id) ?? [];
            group.push(page.id);
            children.set(page.parent_id, group);
        }
        for (const id of excluded) for (const child of children.get(id) ?? []) excluded.add(child);
    }
    const available = pages.filter((page) => !excluded.has(page.id));
    const siblings = available.filter((page) => page.parent_id === parent);
    return (
        <>
            <label className="grid gap-1.5">
                Parent page
                <NativeSelect
                    name="parent_id"
                    value={parent ?? ''}
                    onChange={(event) => setParent(event.target.value ? Number(event.target.value) : null)}
                >
                    <option value="">Top level</option>
                    {available
                        .toSorted((a, b) => a.caption.localeCompare(b.caption))
                        .map((item) => (
                            <option key={item.id} value={item.id}>
                                {item.caption} (#{item.id})
                            </option>
                        ))}
                </NativeSelect>
            </label>
            {!current && (
                <PageAccess
                    key={parent ?? 'root'}
                    creating
                    permission={pages.find((page) => page.id === parent)?.required_permission ?? null}
                />
            )}
            {current && (
                <>
                    <input type="hidden" name="page_id" value={current.id} />
                    <input type="hidden" name="previous_parent_id" value={current.parent_id ?? ''} />
                    <input type="hidden" name="previous_position" value={current.position} />
                    <label className="grid gap-1.5">
                        Insert before
                        <NativeSelect key={parent ?? 'root'} name="before_id">
                            <option value="">End of list</option>
                            {siblings.map((item) => (
                                <option key={item.id} value={item.id}>
                                    {item.caption} (#{item.id})
                                </option>
                            ))}
                        </NativeSelect>
                    </label>
                </>
            )}
        </>
    );
}

function operation(action: Action) {
    switch (action.kind) {
        case 'create':
            return {
                title: 'Add page',
                submit: 'Create page',
                path: 'pages',
                method: 'post',
                description: 'Choose where this page belongs. New pages start hidden from shop navigation.',
            } as const;
        case 'edit':
            return {
                title: 'Edit page',
                submit: 'Save changes',
                path: 'pages/' + action.page.id,
                method: 'put',
                description: 'Lower positions appear first. Hiding a page keeps its offers available for purchase.',
            } as const;
        case 'move':
            return {
                title: 'Move page',
                submit: 'Move page',
                path: 'page-moves',
                method: 'post',
                description: 'Move “' + action.page.caption + '” together with its subpages and offers.',
            } as const;
        case 'sort':
            return {
                title: 'Sort child pages A-Z?',
                submit: 'Sort pages',
                path: 'page-sorts',
                method: 'post',
                description:
                    'Reorder the direct subpages of “' +
                    action.page.caption +
                    '” alphabetically. Offers and deeper pages keep their order.',
            } as const;
        case 'delete':
            return {
                title: 'Delete empty page?',
                submit: 'Delete page',
                path: 'pages/' + action.page.id,
                method: 'delete',
                description:
                    'Permanently delete “' +
                    action.page.caption +
                    '” (#' +
                    action.page.id +
                    '). This cannot be undone.',
            } as const;
        case 'remove':
            return {
                title: 'Remove from page?',
                submit: 'Remove from page',
                path: 'removals',
                method: 'post',
                description:
                    'Remove these listings from “' +
                    action.page.caption +
                    '” (#' +
                    action.page.id +
                    '). Other pages and the furniture definitions stay intact.',
            } as const;
        case 'transfer':
            return {
                title: 'Move to another page?',
                submit: 'Move offers',
                path: 'moves',
                method: 'post',
                description:
                    'Move the selection from “' +
                    action.page.caption +
                    '” (#' +
                    action.page.id +
                    ') to “' +
                    action.target.caption +
                    '” (#' +
                    action.target.id +
                    ').',
            } as const;
    }
}

export function PageActions({
    action: active,
    pages,
    onClose,
    onSaved,
}: {
    action: Action | null;
    pages: Page[];
    onClose: () => void;
    onSaved: (action: Action, pages: Page[]) => void;
}) {
    const [last, setLast] = useState(active);
    if (active && active !== last) setLast(active);
    const action = active ?? last;
    if (!action) return null;
    const { title, submit, path, method, description } = operation(action);
    const current = action.kind === 'edit' ? action.page : undefined;
    return (
        <Dialog
            open={active !== null}
            onOpenChangeComplete={(open) => {
                if (!open) setLast(null);
            }}
            onOpenChange={(open) => {
                if (!open) onClose();
            }}
        >
            <DialogContent
                className={current || action.kind === 'create' ? 'grid-rows-1 sm:max-w-xl' : 'grid-rows-1 sm:max-w-md'}
            >
                <Form
                    key={path + method + ('page' in action ? action.page.id : action.parent)}
                    action={'/catalogue/' + path}
                    method={method}
                    options={{ preserveScroll: true }}
                    onSuccess={(response) => {
                        if (!response.props.error)
                            onSaved(action, (response.props.catalogue as { pages: Page[] } | null)?.pages ?? []);
                    }}
                    className="grid min-h-0 grid-cols-1 grid-rows-[auto_minmax(4rem,1fr)_auto]"
                >
                    {({ errors, processing }) => (
                        <>
                            <DialogHeader className="pb-4">
                                <DialogTitle>{title}</DialogTitle>
                            </DialogHeader>
                            <div className="-mx-4 grid grid-cols-1 content-start gap-4 overflow-y-auto overscroll-contain border-t p-4 text-sm">
                                <DialogDescription>{description}</DialogDescription>
                                {action.kind === 'sort' && (
                                    <input type="hidden" name="page_id" value={action.page.id} />
                                )}
                                {action.kind === 'move' && (
                                    <Destination pages={pages} current={action.page} initial={action.page.parent_id} />
                                )}
                                {(action.kind === 'edit' || action.kind === 'create') && (
                                    <>
                                        <label className="grid gap-1.5">
                                            Caption
                                            <Input
                                                name="caption"
                                                required
                                                maxLength={128}
                                                defaultValue={current?.caption}
                                            />
                                        </label>
                                        {action.kind === 'create' && (
                                            <Destination pages={pages} initial={action.parent} />
                                        )}
                                        <div className="grid grid-cols-3 gap-3">
                                            <label className="grid gap-1.5">
                                                Position
                                                <Input
                                                    name="position"
                                                    type="number"
                                                    required
                                                    defaultValue={current?.position ?? 0}
                                                />
                                            </label>
                                            <Choice
                                                name="visible"
                                                label="Visible"
                                                checked={current?.visible ?? false}
                                            />
                                            <Choice name="enabled" label="Enabled" checked={current?.enabled ?? true} />
                                        </div>
                                        {current && (
                                            <PageAccess creating={false} permission={current.required_permission} />
                                        )}
                                        <PageDesign page={current} />
                                    </>
                                )}
                                {'offers' in action && (
                                    <>
                                        <input type="hidden" name="page_id" value={action.page.id} />
                                        <input
                                            type="hidden"
                                            name="offer_ids"
                                            value={JSON.stringify(action.offers.map((o) => o.id))}
                                        />
                                        {action.kind === 'transfer' && (
                                            <input type="hidden" name="target_id" value={action.target.id} />
                                        )}
                                        <p className="font-medium">
                                            {action.offers.length} {action.offers.length === 1 ? 'offer' : 'offers'}
                                        </p>
                                        <ul className="divide-y rounded-lg border">
                                            {action.offers.map((offer) => (
                                                <li key={offer.id} className="flex items-center gap-3 px-3 py-2">
                                                    <ProductIcon product={offer.products[0]} className="size-8" />
                                                    <span className="min-w-0 flex-1 wrap-anywhere">
                                                        {offer.name}
                                                        {offer.products.map(
                                                            (product) =>
                                                                product.badge_code && (
                                                                    <span
                                                                        className="block text-xs text-muted-foreground"
                                                                        key={product.badge_code}
                                                                    >
                                                                        Badge {product.badge_code}
                                                                    </span>
                                                                ),
                                                        )}
                                                    </span>
                                                    <span className="text-xs text-muted-foreground">#{offer.id}</span>
                                                </li>
                                            ))}
                                        </ul>
                                    </>
                                )}
                                {Object.entries(errors).map(([field, error]) => (
                                    <p key={field} className="text-destructive" role="alert">
                                        {error}
                                    </p>
                                ))}
                            </div>
                            <DialogFooter>
                                <DialogClose render={<Button type="button" variant="outline" disabled={processing} />}>
                                    Cancel
                                </DialogClose>
                                <Button
                                    type="submit"
                                    variant={
                                        action.kind === 'remove' || action.kind === 'delete' ? 'destructive' : 'default'
                                    }
                                    disabled={processing}
                                >
                                    {processing ? 'Saving…' : submit}
                                </Button>
                            </DialogFooter>
                        </>
                    )}
                </Form>
            </DialogContent>
        </Dialog>
    );
}
