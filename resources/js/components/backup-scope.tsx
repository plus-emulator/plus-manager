import { ArchiveIcon, DatabaseIcon, FolderIcon } from 'lucide-react';

import { Badge } from '@/components/ui/badge';

export const backupOptions = {
    all: {
        label: 'All',
        job: 'Full backup',
        description: 'The database and hotel files in one backup.',
        button: 'Create full backup',
        icon: ArchiveIcon,
    },
    database: {
        label: 'Database only',
        job: 'Database backup',
        description: 'Player accounts, rooms, inventory and progress.',
        button: 'Back up database',
        icon: DatabaseIcon,
    },
    files: {
        label: 'Files only',
        job: 'File backup',
        description: 'Hotel files, game data and custom assets.',
        button: 'Back up files',
        icon: FolderIcon,
    },
};

export type BackupScope = keyof typeof backupOptions;

export const restoreOptions = {
    database: {
        label: 'Database',
        description: 'Replaces the whole hotel database. Players lose progress made after this backup.',
        icon: DatabaseIcon,
    },
    assets: {
        label: 'Assets',
        description: 'Replaces the saved clothing and furniture files and their game data. Newer files stay.',
        icon: FolderIcon,
    },
};

export type RestorePart = keyof typeof restoreOptions;
export type RestoreParts = RestorePart | 'all';

export const restoreJobs: Record<RestoreParts, string> = {
    database: 'R2 database restore',
    assets: 'R2 asset restore',
    all: 'R2 database and asset restore',
};

export function ScopeBadge({ scope }: { scope: BackupScope }) {
    const { icon: Icon, label } = backupOptions[scope];
    return (
        <Badge variant="secondary">
            <Icon />
            {scope === 'all' ? 'Full backup' : label}
        </Badge>
    );
}
