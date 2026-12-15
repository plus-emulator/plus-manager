import { createCatalogue } from './catalogue';
import { hotelRoles } from './hotel-roles';
import { demoImage } from './images';
import type { DemoPage, DemoRequest } from './types';

function text(value: unknown) {
    return typeof value === 'string' ? value.trim() : '';
}

function checked(value: unknown) {
    return value === true || value === 1 || value === '1';
}

function setting(key: string, label: string, max: number, value: string) {
    return { key, label, max, value };
}

const settings = [
    setting('catalog.enabled', 'Open the catalogue', 1, '1'),
    setting('catalog.group.purchase.cost', 'Group price in credits', 100000, '10'),
    setting('camera.enabled', 'Enable the camera', 1, '1'),
    setting('camera.price.credits', 'Photo price in credits', 100000, '2'),
    setting('room.item.gifts.enabled', 'Allow gifts', 1, '1'),
    setting('room.item.placement_limit', 'Furniture per room', 30000, '2500'),
    setting('room.pets.placement_limit', 'Pets per room', 100, '10'),
    setting('club.limit.friends.normal', 'Friends per player', 5000, '300'),
    setting('club.limit.friends.member', 'Friends per club member', 5000, '1000'),
    setting('user.currency_scheduler.credit_reward', 'Credits per payout', 100000, '5'),
    setting('user.login.message.enabled', 'Show the login message', 1, '0'),
];

function hotel({ method, data }: DemoRequest): DemoPage | undefined {
    const page = { component: 'Hotel/Index', props: { settings, problem: null } };
    if (method === 'get') return page;
    if (method !== 'put') return;
    const field = settings.find((item) => item.key === data.key);
    const value = Number(data.value);
    if (!field || !Number.isInteger(value) || value < 0 || value > field.max) {
        return { ...page, errors: { value: 'Enter a value within the allowed range.' } };
    }
    field.value = String(value);
    return { ...page, url: '/hotel', status: 'Hotel setting saved.' };
}

function item(id: number, item_name: string, name: string, width = 1, length = 1, kind = 's') {
    return {
        id,
        item_name,
        public_name: name,
        name,
        description: '',
        kind,
        sprite_id: 3000 + id,
        width,
        length,
        allow_trade: true,
        allow_gift: true,
    };
}

const installed = [
    item(1, 'club_sofa', 'HC Sofa', 2),
    item(2, 'chair_plasto', 'Plasto Chair'),
    item(3, 'table_silo_med', 'Silo Table', 2, 2),
    item(4, 'rare_beehive_bulb', 'Beehive Lamp'),
    item(5, 'crystal_c26_window', 'Crystal Window', 1, 1, 'i'),
    item(6, 'rare_dragonlamp', 'Dragon Lamp'),
    item(7, 'throne', 'Throne'),
];

export const { catalogue, sections, offers, lookup } = createCatalogue(installed);

const feed = [
    ['rare_hammock', 'Hammock'],
    ['crystal_r26_icecreammaker', 'Crystal Ice Cream Maker'],
    ['crystal_r26_elephant', 'Crystal Elephant'],
    ['crystal_c26_chaise', 'Crystal Chaise'],
    ['rare_fountain', 'Fountain'],
    ['crystal_c26_window', 'Crystal Window'],
    ['crystal_r26_vase', 'Crystal Vase'],
    ['crystal_c26_cabinet', 'Crystal Cabinet'],
    ['crystal_c26_cushion', 'Crystal Cushion'],
    ['crystal_c26_plinth', 'Crystal Plinth'],
    ['xmas_r26_minimerrygoround', 'Mini Carousel'],
];

function browse(query: URLSearchParams) {
    const search = query.get('search')?.trim() ?? '';
    const match = (text: string) => text.toLowerCase().includes(search.toLowerCase());
    const remote = query.get('source') === 'habboassets';
    return { search, match, remote };
}

function furniture({ path, method, query, data }: DemoRequest): DemoPage | undefined {
    const importing = method === 'post' && path === '/furniture/imports';
    const current = installed.find((item) => path === '/furniture/' + item.id);
    let status;
    let errors;
    if (importing) {
        const selection = text(data.selection).split(',');
        for (const [name, label] of feed) {
            if (!selection.includes(name) || installed.some((entry) => entry.item_name === name)) continue;
            const entry = item(installed.length + 1, name, label, 1, 1, checked(data.wall) ? 'i' : 's');
            installed.unshift({ ...entry, allow_trade: false, allow_gift: false });
        }
        status = 'Furniture imported into the demo.';
    } else if (method === 'put' && current) {
        const name = text(data.name);
        if (!name) errors = { name: 'Enter a furniture name.' };
        else {
            current.name = name;
            current.public_name = name;
            current.description = text(data.description);
            current.allow_trade = checked(data.allow_trade);
            current.allow_gift = checked(data.allow_gift);
            status = 'Furniture saved.';
        }
    } else if (method !== 'get' || path !== '/furniture') return;

    const { remote, search, match } = browse(query);
    const items = installed.filter((entry) => match(entry.name + ' ' + entry.item_name));
    const suggestions = feed
        .filter(([name, label]) => match(name + ' ' + label))
        .map(([name, label]) => ({
            name,
            label,
            installed: installed.some((entry) => entry.item_name === name),
        }));
    return {
        component: 'Furniture/Index',
        props: {
            items: remote ? null : items,
            suggestions: remote ? { items: suggestions, more: false } : null,
            remote,
            search,
            page: 1,
            token: true,
            files: true,
            converter: true,
            problem: null,
        },
        url: method === 'get' ? undefined : '/furniture',
        status,
        errors,
    };
}

function outfit(id: number, kind: string, library: string, revision: string, gender = 'U') {
    return { id, kind, libraries: [library], revision, club: 0, sellable: true, gender, selectable: true };
}

const outfits = [
    outfit(6641, 'ha', 'hat_U_nft26polarbearhat', '76144'),
    outfit(6639, 'he', 'acc_head_U_nftduckheadband', '76044'),
    outfit(6660, 'ch', 'shirt_M_stripeshirt', '76201', 'M'),
    outfit(5871, 'sh', 'shoes_U_nftcolorsneakers2', '76210'),
];

const wardrobe = [
    outfit(6636, 'ca', 'acc_chest_U_gingerbreadbackpack', '76098'),
    outfit(6637, 'ha', 'hat_U_nftpenguinheadband', '76098'),
    outfit(6631, 'he', 'acc_head_U_winterprincesstiara', '76039'),
    outfit(6620, 'ha', 'hat_U_xmastophat', '76074'),
    outfit(6638, 'hr', 'hair_U_shortshag', '76098'),
    outfit(6627, 'cc', 'jacket_F_gingerbreadshortcape', '76111', 'F'),
    outfit(6634, 'fa', 'acc_face_U_santamask', '76076'),
    outfit(6671, 'ca', 'acc_chest_U_popbottle', '76229'),
    outfits[0],
];

function clothing({ path, method, query, data }: DemoRequest): DemoPage | undefined {
    const current = outfits.find((set) => path === '/clothing/' + set.kind + '/' + set.id);
    let status;
    if (method === 'post' && path === '/clothing/sync') {
        const selected = Array.isArray(data.libraries) ? data.libraries : [];
        for (const set of wardrobe) {
            if (selected.includes(set.libraries[0] + ':' + set.revision) && !outfits.includes(set))
                outfits.unshift(set);
        }
        status = 'Clothing imported into the demo.';
    } else if (method === 'put' && current) {
        current.club = Number(data.club);
        current.selectable = checked(data.selectable);
        current.sellable = checked(data.sellable);
        status = 'Clothing saved.';
    } else if (method !== 'get' || path !== '/clothing') return;

    const { remote, search, match } = browse(query);
    const sets = remote ? [] : outfits.filter((set) => match(set.libraries[0] + ' ' + set.id));
    const libraries = remote
        ? wardrobe
              .filter((set) => match(set.libraries[0]))
              .map((set) => ({
                  name: set.libraries[0],
                  revision: set.revision,
                  wearable: true,
                  downloadable: true,
                  pending: false,
                  preview: null,
                  installed: outfits.includes(set),
              }))
        : [];
    return {
        component: 'Clothing/Index',
        props: {
            sets,
            libraries,
            setTypes: [],
            search,
            remote,
            page: 1,
            last_page: 1,
            total: sets.length + libraries.length,
            converter: true,
            problem: null,
        },
        url: method === 'get' ? undefined : '/clothing',
        status,
    };
}

export function content(request: DemoRequest): DemoPage | undefined {
    const { path } = request;
    if (path.startsWith('/assets')) return assets(request);
    if (path === '/hotel') return hotel(request);
    if (path.startsWith('/hotel-roles')) return hotelRoles(request);
    if (path === '/furniture' || path.startsWith('/furniture/')) return furniture(request);
    if (path === '/clothing' || path.startsWith('/clothing/')) return clothing(request);
    if (path === '/catalogue' || path.startsWith('/catalogue/')) return catalogue(request);
}

const roots = [
    { key: 'furniture', label: 'Furniture icons' },
    { key: 'clothing', label: 'Clothing' },
];
const modified = Math.floor(Date.now() / 1000) - 3600;
const removed = new Set<string>();

function assets({ path, method, data, query }: DemoRequest): DemoPage | undefined {
    if (path === '/assets' && method === 'get') return { component: 'Assets/Index', props: { roots } };
    const root = roots.find(({ key }) => path === '/assets/' + key || path === '/assets/' + key + '/files');
    if (!root) return;
    const url = '/assets/' + root.key;
    const files =
        root.key === 'furniture'
            ? installed.map((entry) => entry.item_name + '_icon.png')
            : outfits.map((set) => set.libraries[0] + '.png');
    let status;
    if (method === 'delete' && path === url + '/files' && files.includes(text(data.path))) {
        removed.add(text(data.path));
        status = 'Deleted ' + text(data.path) + ' from the demo.';
    } else if (method !== 'get' || path !== url) return;
    const search = query.get('search') ?? '';
    const entries = files
        .filter((name) => !removed.has(name) && name.toLowerCase().includes(search.toLowerCase()))
        .sort()
        .map((name) => ({
            name,
            path: name,
            kind: 'file',
            modified,
            preview: true,
            size: atob(demoImage(name.slice(0, -4)).split(',')[1]).length,
        }));
    return {
        component: 'Assets/Show',
        url: method === 'get' ? undefined : url,
        status,
        props: {
            game_folder: null,
            root,
            roots,
            path: '',
            search,
            entries: { data: entries, total: entries.length, page: 1, per_page: 100, last_page: 1 },
            max_upload_mb: 0,
        },
    };
}

export const databaseContent = { installed, sections, offers, settings };

export function snapshotHotel() {
    return structuredClone({ ...databaseContent, outfits, removed });
}

export function restoreHotel(snapshot: ReturnType<typeof snapshotHotel>) {
    const saved = structuredClone(snapshot);
    settings.splice(0, settings.length, ...saved.settings);
    installed.splice(0, installed.length, ...saved.installed);
    sections.splice(0, sections.length, ...saved.sections);
    offers.splice(0, offers.length, ...saved.offers);
}

export function restoreAssets(snapshot: ReturnType<typeof snapshotHotel>) {
    for (const saved of snapshot.outfits) {
        const current = outfits.find((set) => set.id === saved.id && set.kind === saved.kind);
        if (current) Object.assign(current, structuredClone(saved));
    }
    const files = [
        ...snapshot.installed.map((item) => item.item_name + '_icon.png'),
        ...snapshot.outfits.map((set) => set.libraries[0] + '.png'),
    ];
    for (const file of files) {
        if (!snapshot.removed.has(file)) removed.delete(file);
    }
}
