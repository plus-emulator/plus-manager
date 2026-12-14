import { AssetPreview } from '@/components/asset-preview';
import { demoImage } from './images';

export function DemoPreview({ name, className }: { name: string; className?: string }) {
    return (
        <AssetPreview
            name={name}
            thumbnail={demoImage(name + '_icon')}
            fullSize={demoImage(name)}
            className={className}
        />
    );
}
