import { demoImage } from '@/demo/images';
import { ArmchairIcon, AwardIcon, FolderIcon } from 'lucide-react';
import { useState } from 'react';
import { cn } from 'cn';
import type { Product } from './types';

function Artwork({
    name,
    kind,
    className,
}: {
    name: string | null;
    kind: 'page' | 'furni' | 'header' | 'badge';
    className?: string;
}) {
    const [failed, setFailed] = useState<string>();
    const Fallback = kind === 'badge' ? AwardIcon : kind === 'furni' ? ArmchairIcon : FolderIcon;
    const url =
        import.meta.env.MODE === 'demo'
            ? demoImage(kind === 'page' ? 'icon_' + name : kind === 'furni' ? name + '_icon' : String(name))
            : '/catalogue/icons?kind=' + kind + '&name=' + encodeURIComponent(name ?? '');
    if (!name || !url || failed === url) {
        return kind === 'header' ? null : <Fallback aria-hidden className={cn('text-muted-foreground', className)} />;
    }
    return (
        <img
            alt={kind === 'badge' ? 'Badge ' + name : ''}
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
    return <Artwork name={icon > 0 ? String(icon) : null} kind="page" className="size-5 shrink-0 object-scale-down" />;
}

export function FurniIcon({ name, className }: { name: string | null; className?: string }) {
    return <Artwork name={name} kind="furni" className={className ?? 'size-10'} />;
}

export function ProductIcon({ product, className }: { product?: Product; className: string }) {
    if (product?.kind === 'badge') {
        return <Artwork name={product.badge_code} kind="badge" className={cn(className, 'object-scale-down')} />;
    }
    return <FurniIcon name={product?.item_name ?? null} className={className} />;
}

export function PageBanner({ name }: { name: string }) {
    return <Artwork name={name} kind="header" className="max-h-14 max-w-full justify-self-center rounded-md" />;
}
