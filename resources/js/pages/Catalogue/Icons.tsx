import { ArmchairIcon, FolderIcon } from 'lucide-react';
import { useState } from 'react';
import { cn } from 'cn';

function Artwork({
    name,
    kind,
    className,
}: {
    name: string | null;
    kind: 'page' | 'furni' | 'header';
    className?: string;
}) {
    const [failed, setFailed] = useState<string>();
    const Fallback = kind === 'furni' ? ArmchairIcon : FolderIcon;
    const url = '/catalogue/icons?kind=' + kind + '&name=' + encodeURIComponent(name ?? '');
    if (!name || failed === url) {
        return kind === 'header' ? null : <Fallback aria-hidden className={cn('text-muted-foreground', className)} />;
    }
    return (
        <img
            alt=""
            loading="lazy"
            decoding="async"
            draggable={false}
            className={cn('pointer-events-none object-contain [image-rendering:pixelated]', className)}
            onError={() => setFailed(url)}
            src={url}
        />
    );
}

export function PageIcon({ icon }: { icon: number }) {
    return <Artwork name={icon > 0 ? String(icon) : null} kind="page" className="size-5 shrink-0" />;
}

export function FurniIcon({ name, className }: { name: string | null; className?: string }) {
    return <Artwork name={name?.replaceAll('*', '_') ?? null} kind="furni" className={className ?? 'size-10'} />;
}

export function PageBanner({ name }: { name: string }) {
    return <Artwork name={name} kind="header" className="max-h-24 max-w-full justify-self-center rounded-md" />;
}
