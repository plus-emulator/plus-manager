import { Link } from '@inertiajs/react';
import { ChevronRightIcon, FolderIcon } from 'lucide-react';

import { PageHeader } from '@/components/page-header';
import type { AssetRoot } from '@/types';

export default function Index({ roots }: { roots: AssetRoot[] }) {
    return (
        <>
            <PageHeader
                title="Assets"
                description={
                    import.meta.env.MODE === 'demo'
                        ? 'Browse and delete sample files. Restore them from a backup in Maintenance.'
                        : 'Browse, upload and delete the files the hotel shows to players.'
                }
            />
            {roots.length === 0 ? (
                <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                    No asset folders are set. Add them to <code className="font-mono">ASSET_ROOTS</code> in the panel
                    settings, as <code className="font-mono">Label=/absolute/path</code> pairs.
                </section>
            ) : (
                <ul className="grid gap-3 sm:grid-cols-2">
                    {roots.map((root) => (
                        <li key={root.key}>
                            <Link
                                href={`/assets/${root.key}`}
                                prefetch={import.meta.env.MODE !== 'demo'}
                                className="flex items-center gap-3 rounded-xl border bg-card px-4 py-3.5 shadow-xs transition-colors hover:bg-muted/50 focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:outline-none"
                            >
                                <FolderIcon className="size-5 text-muted-foreground" />
                                <span className="flex-1 font-medium">{root.label}</span>
                                <ChevronRightIcon className="size-4 text-muted-foreground" />
                            </Link>
                        </li>
                    ))}
                </ul>
            )}
        </>
    );
}
