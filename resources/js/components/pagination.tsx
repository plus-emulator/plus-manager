import { Link } from '@inertiajs/react';
import { ChevronLeftIcon, ChevronRightIcon } from 'lucide-react';

import { Button } from '@/components/ui/button';
import type { Paginated } from '@/types';

export function Pagination<T>({ paginator, noun }: { paginator: Paginated<T>; noun: string }) {
    if (paginator.total === 0) {
        return null;
    }

    const pages = paginator.links.slice(1, -1);

    return (
        <nav aria-label="Pages" className="flex flex-wrap items-center justify-between gap-3 pt-4">
            <p className="text-sm text-muted-foreground tabular-nums">
                {paginator.from}-{paginator.to} of {paginator.total} {noun}
            </p>
            {paginator.last_page > 1 && (
                <div className="flex items-center gap-1">
                    <PageButton href={paginator.prev_page_url} label="Previous page">
                        <ChevronLeftIcon />
                    </PageButton>
                    {pages.map((link, index) =>
                        link.url === null ? (
                            <span key={`gap-${index}`} className="px-2 text-sm text-muted-foreground">
                                ...
                            </span>
                        ) : (
                            <Button
                                key={link.url}
                                asChild
                                size="icon"
                                variant={link.active ? 'secondary' : 'ghost'}
                                className="tabular-nums"
                            >
                                <Link
                                    href={link.url}

                                    aria-current={link.active ? 'page' : undefined}
                                >
                                    {link.label}
                                </Link>
                            </Button>
                        ),
                    )}
                    <PageButton href={paginator.next_page_url} label="Next page">
                        <ChevronRightIcon />
                    </PageButton>
                </div>
            )}
        </nav>
    );
}

function PageButton({ href, label, children }: { href: string | null; label: string; children: React.ReactNode }) {
    if (href === null) {
        return (
            <Button size="icon" variant="ghost" disabled aria-label={label}>
                {children}
            </Button>
        );
    }

    return (
        <Button asChild size="icon" variant="ghost">
            <Link href={href} aria-label={label}>
                {children}
            </Link>
        </Button>
    );
}
