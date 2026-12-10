import '../css/app.css';
import { createInertiaApp, router } from '@inertiajs/react';
import type { Page } from '@inertiajs/core';
import { toast } from 'sonner';

import { Toaster } from '@/components/ui/sonner';
import { TooltipProvider } from '@/components/ui/tooltip';
import AppLayout from '@/layouts/app-layout';

function showFlash(page: Page) {
    const { status, error } = page.props;

    if (typeof status === 'string' && status !== '') {
        toast.success(status);
    }

    if (typeof error === 'string' && error !== '') {
        toast.error(error);
    }
}

if (typeof window !== 'undefined') {
    // `success` skips back and forward navigation, so a message is not shown twice.
    router.on('success', (event) => showFlash(event.detail.page));

    const stopInitial = router.on('navigate', (event) => {
        stopInitial();
        showFlash(event.detail.page);
    });
}

void createInertiaApp({
    serverHead: true,
    title: (title, page) => {
        const appName = typeof page.props.name === 'string' ? page.props.name : 'Plus Manager';

        return title ? `${title} - ${appName}` : appName;
    },
    layout: (name) => (name === 'Auth/Login' || name === 'Error' ? undefined : AppLayout),
    withApp: (app) => (
        <TooltipProvider>
            {app}
            <Toaster position="top-right" closeButton />
        </TooltipProvider>
    ),
    progress: {
        color: 'var(--primary)',
    },
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}
