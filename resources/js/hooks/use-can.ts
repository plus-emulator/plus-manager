import { usePage } from '@inertiajs/react';

import type { Permission } from '@/types';

export function useCan() {
    const { permissions } = usePage().props.auth;

    return (permission: Permission) => permissions.includes(permission);
}
