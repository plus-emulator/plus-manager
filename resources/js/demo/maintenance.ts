import type { ComponentProps } from 'react';
import { restoreDatabase, snapshotDatabase } from './database';
import type Maintenance from '@/pages/Maintenance/Index';
import { restoreAssets, restoreHotel, snapshotHotel } from './content';
import type { DemoPage, DemoRequest } from './types';

type MaintenanceInfo = NonNullable<ComponentProps<typeof Maintenance>['maintenance']>;
type Job = NonNullable<MaintenanceInfo['last']>;
type Backup = {
    info: MaintenanceInfo['backups'][number];
    snapshot: ReturnType<typeof snapshotHotel>;
    database: ReturnType<typeof snapshotDatabase>;
};

function backup(time: number, assets: boolean): Backup {
    const utc = new Date(time).toISOString().replaceAll(/[-:]/g, '');
    const id = utc.replace('T', '-').replace('.', '-').replace('Z', '000000');
    const snapshot = snapshotHotel();
    const bytes = 3527808 + (assets ? (snapshot.installed.length + snapshot.outfits.length) * 65536 : 0);
    return { info: { id, bytes, assets }, snapshot, database: snapshotDatabase() };
}

const backups = [backup(Date.now() - 3_600_000, true), backup(Date.now() - 86_400_000, false)];
let last: Job | null = null;
let updateAvailable = true;

function maintenancePage(): DemoPage {
    const maintenance: MaintenanceInfo = { last, backups: backups.map(({ info }) => info) };
    return { component: 'Maintenance/Index', props: { configured: true, maintenance }, url: '/maintenance' };
}

const started = {
    check: 'Checking for updates.',
    update: 'Installing updates.',
    backup: 'Creating a database and asset backup.',
    restore: 'Restoring the database.',
    assets: 'Restoring assets.',
} satisfies Record<Job['action'], string>;

function isAction(action: unknown): action is Job['action'] {
    return typeof action === 'string' && Object.hasOwn(started, action);
}

function start({ action, target, confirmation }: DemoRequest['data']): DemoPage {
    if (last?.state === 'running') {
        return { ...maintenancePage(), errors: { action: 'Another job is running. Wait for it to finish.' } };
    }
    if (!isAction(action)) {
        return { ...maintenancePage(), errors: { action: 'Choose a maintenance action.' } };
    }
    const recovery = action === 'restore' || action === 'assets';
    const selected = backups.find(({ info }) => info.id === target && (action !== 'assets' || info.assets));
    if (recovery ? !selected : target !== undefined) {
        return { ...maintenancePage(), errors: { target: 'Choose a backup from the list.' } };
    }
    const expected = recovery ? 'RESTORE' : action === 'update' ? 'UPDATE' : undefined;
    if (confirmation !== expected) {
        return { ...maintenancePage(), errors: { confirmation: 'Enter the confirmation word exactly as shown.' } };
    }

    const now = Date.now();
    const job: Job = { action, state: 'running', started: Math.floor(now / 1000) };
    last = job;
    if (action !== 'check') {
        backups.unshift(backup(now, true));
        if (backups.length > 7) backups.pop();
    }
    if (action === 'update') updateAvailable = false;
    if (action === 'restore' && selected) {
        restoreHotel(selected.snapshot);
        restoreDatabase(selected.database);
    }
    if (action === 'assets' && selected) restoreAssets(selected.snapshot);

    // Keep recovery atomic. Only the progress indicator waits for the next poll.
    window.setTimeout(() => {
        job.state = action === 'check' ? (updateAvailable ? 'available' : 'current') : 'succeeded';
    }, 1200);
    return { ...maintenancePage(), status: started[action] };
}

export function maintenance(request: DemoRequest): DemoPage | undefined {
    const { path, method } = request;
    if (path === '/backups' && method === 'get') {
        return {
            component: 'Backups/Index',
            props: { configured: false, backups: null, bucket: null, nightly: false },
            url: path,
        };
    }
    if (path === '/maintenance' && method === 'get') return maintenancePage();
    if (path === '/maintenance' && method === 'post') return start(request.data);
}
