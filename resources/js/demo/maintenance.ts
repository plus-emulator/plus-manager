import type { ComponentProps } from 'react';
import { restoreDatabase, snapshotDatabase } from './database';
import type { BackupScope } from '@/components/backup-scope';
import type Maintenance from '@/pages/Maintenance/Index';
import { restoreAssets, restoreHotel, snapshotHotel } from './content';
import type { DemoPage, DemoRequest } from './types';

type MaintenanceInfo = NonNullable<ComponentProps<typeof Maintenance>['maintenance']>;
type Job = NonNullable<MaintenanceInfo['last']>;
type Backup = {
    time: number;
    info: MaintenanceInfo['backups'][number];
    snapshot: ReturnType<typeof snapshotHotel>;
    database: ReturnType<typeof snapshotDatabase> | null;
};

function backup(time: number, scope: BackupScope): Backup {
    const assets = scope !== 'database';
    const database = scope === 'files' ? null : snapshotDatabase();
    const utc = new Date(time).toISOString().replaceAll(/[-:]/g, '');
    const id = utc.replace('T', '-').replace('.', '-').replace('Z', '000000');
    const snapshot = snapshotHotel();
    const bytes =
        (database ? 3527808 : 0) + (assets ? (snapshot.installed.length + snapshot.outfits.length) * 65536 : 0);
    return { time, info: { id, bytes, assets, scope }, snapshot, database };
}

function archive({ info }: Backup) {
    return info.scope === 'database' || info.scope === 'files' ? info.id + '-' + info.scope : info.id;
}

const backups = [backup(Date.now() - 3_600_000, 'all'), backup(Date.now() - 86_400_000, 'database')];
let last: Job | null = null;
let updateAvailable = true;

function maintenancePage(): DemoPage {
    const maintenance: MaintenanceInfo = { last, selective: true, r2: true, backups: backups.map(({ info }) => info) };
    return { component: 'Maintenance/Index', props: { configured: true, maintenance }, url: '/maintenance' };
}

function backupsPage(): DemoPage {
    const uploaded = backups.map((backup) => ({
        id: archive(backup),
        bytes: backup.info.bytes,
        uploaded: Math.floor(backup.time / 1000),
        protected: true,
    }));
    return {
        component: 'Backups/Index',
        props: { configured: true, restore: true, backups: uploaded, bucket: 'demo-hotel', nightly: false },
        url: '/backups',
    };
}

const started = {
    check: 'Checking for updates.',
    update: 'Installing updates.',
    backup: 'Creating backup.',
    restore: 'Restoring the database.',
    assets: 'Restoring assets.',
    recover: 'Restore started. You can leave this page and check back later.',
} satisfies Record<Job['action'], string>;

function isAction(action: unknown): action is Job['action'] {
    return typeof action === 'string' && Object.hasOwn(started, action);
}

function start({ action, target, confirmation }: DemoRequest['data']): DemoPage {
    if (last?.state === 'running') {
        return { ...maintenancePage(), errors: { action: 'Another job is running. Wait for it to finish.' } };
    }
    if (!isAction(action) || action === 'recover') {
        return { ...maintenancePage(), errors: { action: 'Choose a maintenance action.' } };
    }
    const recovery = action === 'restore' || action === 'assets';
    const scope = action === 'backup' && (target === 'files' || target === 'database') ? target : 'all';
    const selected = backups.find(
        ({ info, database }) => info.id === target && (action === 'assets' ? info.assets : database),
    );
    if (recovery ? !selected : target !== undefined && scope === 'all') {
        return { ...maintenancePage(), errors: { target: 'Choose a backup from the list.' } };
    }
    const expected = recovery ? 'RESTORE' : action === 'update' ? 'UPDATE' : undefined;
    if (confirmation !== expected) {
        return { ...maintenancePage(), errors: { confirmation: 'Enter the confirmation word exactly as shown.' } };
    }

    const now = Date.now();
    const job: Job = { action, state: 'running', started: Math.floor(now / 1000) };
    if (action === 'backup') job.scope = scope;
    last = job;
    if (action !== 'check') {
        backups.unshift(backup(now, scope));
        if (backups.length > 7) backups.pop();
    }
    if (action === 'update') updateAvailable = false;
    if (action === 'restore' && selected?.database) {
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

function recover(selected: Backup, { parts, confirmation }: DemoRequest['data']): DemoPage {
    const held =
        selected.info.scope === 'database' ? ['database'] : selected.info.scope === 'files' ? ['assets'] : null;
    if ((parts !== 'database' && parts !== 'assets' && parts !== 'all') || (held && !held.includes(parts))) {
        return { ...backupsPage(), errors: { parts: 'This backup does not hold that data.' } };
    }
    if (confirmation !== 'RESTORE') {
        return { ...backupsPage(), errors: { confirmation: 'Enter the confirmation word exactly as shown.' } };
    }
    if (last?.state === 'running') {
        return { ...backupsPage(), errors: { parts: 'Another job is running. Wait for it to finish.' } };
    }
    const now = Date.now();
    const job: Job = { action: 'recover', parts, state: 'running', started: Math.floor(now / 1000) };
    last = job;
    backups.unshift(backup(now, 'all'));
    if (backups.length > 7) backups.pop();
    if (parts !== 'assets' && selected.database) {
        restoreHotel(selected.snapshot);
        restoreDatabase(selected.database);
    }
    if (parts !== 'database') restoreAssets(selected.snapshot);
    window.setTimeout(() => {
        job.state = 'succeeded';
    }, 1200);
    return { ...maintenancePage(), status: started.recover };
}

export function maintenance(request: DemoRequest): DemoPage | undefined {
    const { path, method } = request;
    if (path === '/backups' && method === 'get') return backupsPage();
    const selected =
        method === 'post' && backups.find((backup) => path === '/backups/' + archive(backup) + '/restores');
    if (selected) return recover(selected, request.data);
    if (path === '/maintenance' && method === 'get') return maintenancePage();
    if (path === '/maintenance' && method === 'post') return start(request.data);
}
