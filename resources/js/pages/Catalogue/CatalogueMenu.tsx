import { ContextMenu } from '@base-ui/react/context-menu';
import type { LucideIcon } from 'lucide-react';
import type { ReactElement } from 'react';
import { DropdownMenuContent, DropdownMenuItem } from '@/components/ui/dropdown-menu';

type MenuAction = {
    label: string;
    icon: LucideIcon;
    run: () => void;
    disabled?: boolean;
    destructive?: boolean;
};

export function openCatalogueMenu(target: HTMLElement) {
    const rect = target.getBoundingClientRect();
    target.dispatchEvent(
        new MouseEvent('contextmenu', {
            bubbles: true,
            cancelable: true,
            clientX: rect.left + rect.width / 2,
            clientY: rect.top + rect.height / 2,
        }),
    );
}

export function CatalogueMenu({
    actions,
    onOpen,
    children,
}: {
    actions: MenuAction[];
    onOpen?: () => void;
    children: ReactElement;
}) {
    if (!actions.length) return children;
    return (
        <ContextMenu.Root
            onOpenChange={(open) => {
                if (open) onOpen?.();
            }}
        >
            <ContextMenu.Trigger
                render={children}
                onKeyDown={(event) => {
                    if (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey)) {
                        event.preventDefault();
                        event.stopPropagation();
                        openCatalogueMenu(event.currentTarget);
                    }
                }}
            />
            <DropdownMenuContent
                className="w-auto min-w-48 max-w-[calc(100vw-1rem)] motion-reduce:transition-none"
                sideOffset={2}
            >
                {actions.map(({ label, icon: Icon, run, disabled, destructive }) => (
                    <DropdownMenuItem
                        key={label}
                        disabled={disabled}
                        onClick={run}
                        variant={destructive ? 'destructive' : 'default'}
                        className="min-h-8 gap-2 px-2 pointer-coarse:min-h-11"
                    >
                        <Icon aria-hidden />
                        {label}
                    </DropdownMenuItem>
                ))}
            </DropdownMenuContent>
        </ContextMenu.Root>
    );
}
