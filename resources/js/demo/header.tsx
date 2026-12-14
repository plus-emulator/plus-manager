import { router } from '@inertiajs/react';
import { useEffect } from 'react';
import { useSidebar } from '@/components/ui/sidebar';

export function DemoHeader() {
    const { setOpenMobile } = useSidebar();
    useEffect(
        () =>
            router.on('start', ({ detail }) => {
                if (!detail.visit.async) setOpenMobile(false);
            }),
        [setOpenMobile],
    );

    return (
        <div className="ml-3 flex flex-1 items-center gap-3 text-xs">
            <span className="rounded-md bg-primary px-2 py-1 font-semibold text-primary-foreground">
                Demo {import.meta.env.VITE_MANAGER_VERSION}
            </span>
            <span className="hidden text-muted-foreground min-[375px]:inline">
                <span className="hidden sm:inline">Changes stay in this tab. </span>Uploads are off.
            </span>
            <button
                type="button"
                className="ml-auto cursor-pointer rounded-md border px-3 py-2 font-medium hover:bg-muted"
                onClick={() => window.location.replace(window.location.pathname)}
            >
                Reset demo
            </button>
        </div>
    );
}
