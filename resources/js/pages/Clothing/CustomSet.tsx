import { useForm } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';
import { FieldError } from '@/components/field-error';
import { NativeSelect } from '@/components/native-select';
import { PendingLabel } from '@/components/pending-label';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import {
    Dialog,
    DialogClose,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    DialogTrigger,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';

import type { Pending, SetType } from './Index';
const categories: Record<string, string> = {
    hr: 'Hair',
    hd: 'Head',
    ch: 'Shirt',
    lg: 'Legs',
    sh: 'Shoes',
    ha: 'Hat',
    he: 'Head accessory',
    ea: 'Eyewear',
    fa: 'Face accessory',
    ca: 'Chest accessory',
    wa: 'Waist accessory',
    cc: 'Jacket',
    cp: 'Print',
    pt: 'Pet',
    mc: 'Miscellaneous',
};

function element(tag: string, attributes: Record<string, number | string>, children: Element[] = []) {
    const node = document.createElementNS(null, tag);
    for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, String(value));
    node.append(...children);
    return node;
}

function metadata(library: Pending, category: SetType, values: FormData) {
    const xml = new XMLSerializer();
    const figureMap = element(
        'lib',
        { id: library.name, revision: library.revision },
        library.parts.map((part) => element('part', { type: part.type, id: part.id })),
    );
    const parts = library.parts.map(({ type, id }) => {
        const colorindex = Number(values.get('color-' + id));
        return element('part', {
            type,
            id,
            index: Number(values.get('index-' + id)),
            colorindex,
            colorable: Number(colorindex > 0),
        });
    });
    const gender = values.get('gender');
    const set = element(
        'set',
        {
            id: Number(values.get('id')),
            gender: typeof gender === 'string' ? gender : '',
            club: Number(values.get('club')),
            selectable: Number(values.has('selectable')),
            sellable: Number(values.has('sellable')),
            preselectable: 0,
            colorable: Number(parts.some((part) => part.getAttribute('colorable') === '1')),
        },
        parts,
    );
    const group = element('settype', { type: category.type, paletteid: category.paletteId }, [set]);
    const data = {
        library: library.name,
        latest: library.revision,
        figuremap: xml.serializeToString(figureMap),
        figuredata: [{ xml: xml.serializeToString(group) }],
    };
    return new File([JSON.stringify(data)], library.name + '.json', { type: 'application/json' });
}

export function CustomSet({ library, palettes }: { library: Pending; palettes: SetType[] }) {
    const [open, setOpen] = useState(false);
    const form = useForm({ library: library.name, metadata: null as File | null });
    const matches = palettes.filter(({ type: kind }) => library.parts.some((p) => p.type === kind));
    const options = matches.length ? matches : palettes;
    if (!options.length) return null;
    const layers = [...new Set(library.parts.map((p) => p.id))];
    function submit(event: FormEvent<HTMLFormElement>) {
        event.preventDefault();
        const values = new FormData(event.currentTarget);
        const category = options.find((option) => option.type === values.get('category'));
        if (!category || form.processing) return;
        const file = metadata(library, category, values);
        form.transform((data) => ({ ...data, metadata: file }));
        form.post('/clothing/activation', {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => setOpen(false),
        });
    }
    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                if (!form.processing) {
                    form.clearErrors();
                    setOpen(next);
                }
            }}
        >
            <DialogTrigger render={<Button variant="outline" className="max-sm:min-h-11" />}>Create set</DialogTrigger>
            <DialogContent className="sm:max-w-lg">
                <form className="grid gap-4" onSubmit={submit}>
                    <DialogHeader>
                        <DialogTitle>Create a custom set</DialogTitle>
                        <DialogDescription>
                            {library.name} · Revision {library.revision}
                        </DialogDescription>
                    </DialogHeader>
                    <p className="text-sm text-muted-foreground">
                        Use the mapped parts to create one outfit item. Choose an unused set ID. For multiple sets or
                        hidden layers, upload set data instead.
                    </p>
                    <div className="grid grid-cols-2 gap-3">
                        <Label className="grid gap-1.5">
                            Set ID
                            <Input name="id" type="number" inputMode="numeric" min={1} max={2147483647} required />
                        </Label>
                        <Label className="grid gap-1.5">
                            Category
                            <NativeSelect
                                name="category"
                                defaultValue={matches.length === 1 ? matches[0].type : ''}
                                required
                            >
                                <option value="" disabled>
                                    Choose category
                                </option>
                                {options.map(({ type: kind }) => (
                                    <option key={kind} value={kind}>
                                        {categories[kind] ?? kind} ({kind})
                                    </option>
                                ))}
                            </NativeSelect>
                        </Label>
                        <Label className="grid gap-1.5">
                            Fit
                            <NativeSelect name="gender" required defaultValue="">
                                <option disabled value="">
                                    Choose fit
                                </option>
                                <option value="U">Unisex</option>
                                <option value="F">Female</option>
                                <option value="M">Male</option>
                            </NativeSelect>
                        </Label>
                        <Label className="grid gap-1.5">
                            Minimum club level
                            <NativeSelect name="club">
                                <option value="0">Everyone</option>
                                <option value="1">Level 1</option>
                                <option value="2">Level 2</option>
                            </NativeSelect>
                        </Label>
                    </div>
                    <div className="grid gap-2 rounded-lg border p-3">
                        <div className="grid grid-cols-[1fr_4rem_7rem] gap-2 text-xs text-muted-foreground">
                            <span>Parts</span>
                            <span>Layer</span>
                            <span>Colour</span>
                        </div>
                        {layers.map((id, index) => (
                            <div className="grid grid-cols-[1fr_4rem_7rem] items-center gap-2" key={id}>
                                <span className="font-mono text-xs">
                                    {id} ·{' '}
                                    {library.parts
                                        .filter((part) => part.id === id)
                                        .map((part) => part.type)
                                        .join(', ')}
                                </span>
                                <Input
                                    name={'index-' + id}
                                    aria-label={'Layer for ' + id}
                                    type="number"
                                    min={0}
                                    max={255}
                                    required
                                    defaultValue={index}
                                />
                                <NativeSelect name={'color-' + id} aria-label={'Colour for ' + id}>
                                    <option value="0">Original</option>
                                    <option value="1">Primary</option>
                                    <option value="2">Secondary</option>
                                </NativeSelect>
                            </div>
                        ))}
                    </div>
                    <Label className="min-h-8 font-normal">
                        <Checkbox name="selectable" />
                        Show in the outfit editor
                    </Label>
                    <Label className="min-h-8 font-normal">
                        <Checkbox name="sellable" />
                        Require players to own this set
                    </Label>
                    {(form.errors.metadata || form.errors.library) && (
                        <FieldError message={form.errors.metadata ?? form.errors.library} />
                    )}
                    <DialogFooter>
                        <DialogClose render={<Button type="button" variant="outline" disabled={form.processing} />}>
                            Cancel
                        </DialogClose>
                        <Button type="submit" disabled={form.processing}>
                            <PendingLabel pending={form.processing} idle="Create set" busy="Creating" />
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}
