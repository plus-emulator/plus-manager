import type { Page, Product } from '@/pages/Catalogue/types';
import type { DemoPage, DemoRequest } from './types';

type Furniture = { id: number; item_name: string; public_name: string };
type Section = Omit<Page, 'offer_count' | 'can_delete'>;
type Line = { furniture_id: number; amount: number };

const images = ['catalog_header_classics', 'catalog_header_lighting', 'catalog_header_furnimatic'];
const roles = [
    { key: 'moderator', name: 'Moderator', granted_to: ['Moderator', 'Administrator'] },
    { key: 'admin', name: 'Administrator', granted_to: ['Administrator'] },
];

function section(
    id: number,
    caption: string,
    parent_id: number | null,
    icon: number,
    header: string | null = null,
): Section {
    return {
        id,
        caption,
        parent_id,
        icon,
        header,
        teaser: null,
        secondary: null,
        required_permission: null,
        layout: 'default_3x3',
        position: id,
        visible: true,
        enabled: true,
    };
}

function order(a: { position: number }, b: { position: number }) {
    return a.position - b.position;
}

function insert<T extends { id: number; position: number }>(siblings: T[], items: T[], before: number) {
    const rest = siblings.filter((item) => !items.includes(item)).sort(order);
    const index = rest.findIndex((item) => item.id === before);
    rest.splice(index < 0 ? rest.length : index, 0, ...items);
    rest.forEach((item, i) => (item.position = i));
}

function list<T>(value: unknown): T[] {
    const parsed = typeof value === 'string' ? JSON.parse(value) : value;
    return Array.isArray(parsed) ? parsed : [];
}

function checked(value: unknown) {
    return value === true || Number(value) === 1;
}

export function createCatalogue(furniture: Furniture[]) {
    const sections = [
        { ...section(12, 'Furni', null, 1, images[0]), position: 0 },
        section(1, 'Featured', 12, 12, images[0]),
        section(2, 'Lighting', 12, 2, images[1]),
        section(3, 'Rares', null, 3),
        section(4, 'Seating', 12, 4),
        section(5, 'Windows', 12, 5),
        section(6, 'Tables', 12, 6),
        section(7, 'Collections', 12, 7),
        section(8, 'Classics', 7, 8, images[0]),
        section(9, 'Starter packs', 7, 9),
        section(10, 'Limited editions', 3, 10),
        section(11, 'Collectors', 3, 11),
    ];
    let nextPage = 13;
    let nextOffer = 1;
    let selected = 1;
    function offer(page_id: number, name: string, credits: number, lines: Line[], badge_code: string | null = null) {
        const id = nextOffer++;
        return {
            id,
            page_id,
            name,
            credits,
            points: 0,
            points_type: 0,
            enabled: true,
            placements: 1,
            position: id,
            contents: JSON.stringify(lines),
            badge_code,
        };
    }
    function listing(page: number, id: number, price: number) {
        return offer(page, furniture.find((item) => item.id === id)!.item_name, price, [
            { furniture_id: id, amount: 1 },
        ]);
    }
    const offers = [
        listing(1, 1, 15),
        listing(1, 2, 3),
        listing(1, 3, 6),
        listing(1, 5, 8),
        listing(1, 4, 5),
        listing(2, 4, 5),
        listing(3, 6, 50),
        listing(3, 7, 150),
        listing(4, 1, 15),
        listing(4, 2, 3),
        listing(5, 5, 8),
        listing(6, 3, 6),
        listing(8, 1, 15),
        listing(8, 7, 150),
        listing(10, 6, 50),
        listing(11, 7, 150),
        offer(9, 'Living room', 20, [
            { furniture_id: 1, amount: 1 },
            { furniture_id: 3, amount: 1 },
        ]),
        offer(
            1,
            'Collector pack',
            65,
            [
                { furniture_id: 6, amount: 1 },
                { furniture_id: 4, amount: 2 },
            ],
            'WSH10',
        ),
    ];
    type Listing = (typeof offers)[number];
    const children = (parent: number | null) => sections.filter((s) => s.parent_id === parent);
    const listings = (id: number) => offers.filter((o) => o.page_id === id);
    const empty = (id: number) => !children(id).length && !listings(id).length;
    function products(offer: Listing) {
        const products: Product[] = list<Line>(offer.contents).map((line) => {
            const item = furniture.find((f) => f.id === line.furniture_id);
            return {
                ...line,
                kind: 'furni',
                item_name: item?.item_name ?? null,
                public_name: item?.public_name ?? null,
                badge_code: null,
                extra_param: '',
            };
        });
        if (offer.badge_code)
            products.unshift({
                kind: 'badge',
                badge_code: offer.badge_code,
                amount: 1,
                furniture_id: null,
                item_name: null,
                public_name: null,
                extra_param: '',
            });
        return products;
    }
    function lookup(url: URL) {
        if (url.pathname === '/catalogue/roles') return { roles };
        if (url.pathname === '/catalogue/artwork')
            return { images, icons: Array.from({ length: 12 }, (_, i) => i + 1) };
        if (url.pathname === '/catalogue/furniture') {
            const q = url.searchParams.get('q')?.toLowerCase() ?? '';
            return {
                items: furniture.filter((f) => [f.id, f.public_name, f.item_name].join(' ').toLowerCase().includes(q)),
            };
        }
    }
    function savePage(data: DemoRequest['data'], current?: Section) {
        const caption = typeof data.caption === 'string' ? data.caption.trim() : '';
        if (!caption) return { caption: 'Enter a caption.' };
        const entry = current ?? section(nextPage++, caption, Number(data.parent_id) || null, 0);
        Object.assign(entry, {
            caption,
            position: Number(data.position),
            enabled: checked(data.enabled),
            visible: checked(data.visible),
        });
        if (data.icon !== undefined) entry.icon = Number(data.icon);
        if (typeof data.minimum_role === 'string')
            entry.required_permission = data.minimum_role === 'everyone' ? null : data.minimum_role;
        const changes = typeof data.image_changes === 'string' ? JSON.parse(data.image_changes) : {};
        for (const [index, slot] of (['header', 'teaser', 'secondary'] as const).entries()) {
            if (index in changes) entry[slot] = changes[index] || null;
        }
        if (!current) sections.push(entry);
        selected = entry.id;
    }
    function change({ path, method, data }: DemoRequest): Record<string, string> | undefined {
        const page = sections.find((s) => path === '/catalogue/pages/' + s.id);
        const id = Number(data.page_id);
        if (path === '/catalogue/pages' || (page && method === 'put')) return savePage(data, page);
        if (page && method === 'delete' && empty(page.id)) {
            sections.splice(sections.indexOf(page), 1);
            if (selected === page.id) selected = page.parent_id ?? sections[0]?.id;
            return;
        }
        if (path === '/catalogue/page-sorts') {
            children(id)
                .sort((a, b) => a.caption.localeCompare(b.caption))
                .forEach((s, i) => (s.position = i));
            return;
        }
        if (path === '/catalogue/page-moves') {
            const target = sections.find((s) => s.id === id);
            if (!target) return { page_id: 'Choose a page.' };
            const parent = Number(data.parent_id) || null;
            let ancestor = sections.find((s) => s.id === parent);
            while (ancestor) {
                if (ancestor === target) return { parent_id: 'Choose a different parent.' };
                const parentId = ancestor.parent_id;
                ancestor = sections.find((s) => s.id === parentId);
            }
            target.parent_id = parent;
            insert(children(parent), [target], Number(data.before_id));
            return;
        }
        const ids = list<number>(data.offer_ids);
        const picked = listings(id)
            .filter((o) => ids.includes(o.id))
            .sort(order);
        if (path === '/catalogue/removals') {
            for (const item of picked) offers.splice(offers.indexOf(item), 1);
            return;
        }
        if (path === '/catalogue/moves') {
            const target = Number(data.target_id);
            for (const item of picked) item.page_id = target;
            insert(listings(target), picked, Number(data.before_id));
            return;
        }
        const existing = offers.find((o) => path === '/catalogue/offers/' + o.id);
        if (path === '/catalogue/offers' || path === '/catalogue/bundles') {
            const bundle = path === '/catalogue/bundles';
            const lines = bundle
                ? list<Line>(data.products)
                : [{ furniture_id: Number(data.furniture_id), amount: Number(data.amount) }];
            const name = bundle
                ? typeof data.name === 'string'
                    ? data.name.trim()
                    : ''
                : furniture.find((f) => f.id === lines[0].furniture_id)?.item_name;
            if (!name || !lines.length) return { name: 'Choose furniture and enter a name.' };
            const added = offer(id, name, 0, lines);
            offers.push(added);
            picked.push(added);
        } else if (existing) picked.push(existing);
        if (!picked.length) return { page_id: 'Choose a page or offer.' };
        for (const entry of picked)
            Object.assign(entry, {
                credits: Number(data.credits),
                points: Number(data.points),
                points_type: Number(data.points_type),
                enabled: checked(data.enabled),
            });
    }
    function catalogue(request: DemoRequest): DemoPage | undefined {
        const { method, query, path } = request;
        const reading = method === 'get';
        if (reading && path !== '/catalogue') return;
        const errors = reading ? undefined : change(request);
        if (reading) selected = Number(query.get('page_id')) || 1;
        if (!sections.some((s) => s.id === selected)) selected = sections[0]?.id;
        const page = reading ? Math.max(1, Math.floor(Number(query.get('page'))) || 1) : 1;
        const q = reading ? (query.get('q')?.trim() ?? '') : '';
        const start = (page - 1) * 40;
        const matches = listings(selected)
            .sort(order)
            .map((o) => ({ ...o, products: products(o) }))
            .filter((o) =>
                [o.id, o.name, ...o.products.flatMap((p) => [p.item_name, p.public_name, p.badge_code])]
                    .join(' ')
                    .toLowerCase()
                    .includes(q.toLowerCase()),
            );
        const pages = sections
            .map((s) => ({ ...s, offer_count: listings(s.id).length, can_delete: empty(s.id) }))
            .sort(order);
        return {
            component: 'Catalogue/Index',
            props: {
                catalogue: {
                    pages,
                    selected: selected ?? null,
                    offers: matches.slice(start, start + 40),
                    more: matches.length > start + 40,
                    next_offer_id: matches[start + 40]?.id ?? null,
                },
                page,
                q,
                problem: null,
            },
            url: reading ? undefined : '/catalogue?page_id=' + (selected ?? ''),
            errors,
            status: reading || errors ? undefined : 'Demo catalogue saved.',
        };
    }
    return { sections, offers, catalogue, lookup };
}
