import { ImageIcon, ImageOffIcon } from 'lucide-react';
import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogTrigger } from '@/components/ui/dialog';
import { cn } from '@/lib/utils';

type Preview = {
    name: string;
    thumbnail?: string | null;
    fullSize: string;
    className?: string;
    renderOnOpen?: boolean;
};

export function FurniturePreview({ name, icon, className }: { name: string; icon: string | null; className?: string }) {
    return (
        <AssetPreview
            name={name}
            thumbnail={icon}
            className={className}
            renderOnOpen={!icon?.startsWith('https://')}
            fullSize={`https://www.habboassets.com/imaging/furniture/${encodeURIComponent(name)}.png`}
        />
    );
}

export function AssetPreview({ name, thumbnail, fullSize, className, renderOnOpen }: Preview) {
    const [requested, setRequested] = useState<string>();
    const [failedThumbnail, setFailedThumbnail] = useState<string>();
    const [failedRender, setFailedRender] = useState<string>();
    const render = renderOnOpen && requested !== fullSize ? null : fullSize;
    const image = thumbnail && failedThumbnail !== thumbnail ? thumbnail : render;
    const unavailable = image === failedRender && !!image;

    return (
        <Dialog
            onOpenChange={(open) => {
                if (open) setRequested(fullSize);
            }}
        >
            <DialogTrigger
                disabled={unavailable}
                aria-label={unavailable ? `No preview for ${name}` : `Preview ${name}`}
                className={cn(
                    'flex size-12 shrink-0 cursor-zoom-in items-center justify-center rounded-lg bg-muted outline-none hover:ring-1 hover:ring-primary focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-default disabled:text-muted-foreground',
                    className,
                )}
            >
                {unavailable ? (
                    <ImageOffIcon className="size-5" />
                ) : !image ? (
                    <ImageIcon className="size-5 text-muted-foreground" />
                ) : (
                    <img
                        src={image}
                        alt=""
                        loading="lazy"
                        decoding="async"
                        referrerPolicy="no-referrer"
                        className="size-full object-contain [image-rendering:pixelated]"
                        onError={() => (image === fullSize ? setFailedRender(image) : setFailedThumbnail(image))}
                    />
                )}
            </DialogTrigger>
            <DialogContent className="w-fit min-w-[min(22rem,calc(100%-2rem))] sm:max-w-[calc(100%-2rem)]">
                <DialogHeader>
                    <DialogTitle className="leading-snug">{name}</DialogTitle>
                </DialogHeader>
                <FullImage key={fullSize} name={name} fullSize={fullSize} thumbnail={image} />
            </DialogContent>
        </Dialog>
    );
}

function FullImage({ name, fullSize, thumbnail }: Preview) {
    const [source, setSource] = useState<string | null>(fullSize);
    const [size, setSize] = useState<{ width: number; height: number }>();
    const [scale, setScale] = useState(0);

    if (!source) return <p role="status">Preview unavailable.</p>;
    return (
        <>
            <div className="max-h-[65dvh] min-w-0 overflow-auto rounded-lg bg-muted">
                <div className={cn('flex min-h-44 min-w-full items-center justify-center', scale && 'w-max')}>
                    {!size && (
                        <span role="status" className="text-muted-foreground">
                            Loading preview...
                        </span>
                    )}
                    <img
                        src={source}
                        alt={name}
                        referrerPolicy="no-referrer"
                        className={cn(
                            'object-contain [image-rendering:pixelated]',
                            scale ? 'max-w-none shrink-0' : 'min-w-0 max-h-[65dvh]',
                            !size && 'hidden',
                        )}
                        style={size && scale ? { width: size.width * scale } : undefined}
                        onLoad={({ currentTarget }) =>
                            setSize({ width: currentTarget.naturalWidth, height: currentTarget.naturalHeight })
                        }
                        onError={() =>
                            setSource(source === fullSize && thumbnail && thumbnail !== fullSize ? thumbnail : null)
                        }
                    />
                </div>
            </div>
            {source !== fullSize && <p role="status">Only the thumbnail is available.</p>}
            {size && (
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="text-muted-foreground tabular-nums">
                        {size.width} × {size.height} px
                    </span>
                    <div className="flex gap-1">
                        {[0, 1, 2, 4].map((level) => (
                            <Button
                                key={level}
                                size="sm"
                                className="max-sm:size-11"
                                variant={scale === level ? 'secondary' : 'ghost'}
                                aria-pressed={scale === level}
                                onClick={() => setScale(level)}
                            >
                                {level ? level + '×' : 'Fit'}
                            </Button>
                        ))}
                    </div>
                </div>
            )}
        </>
    );
}
