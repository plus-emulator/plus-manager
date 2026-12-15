import { cn } from 'cn';
import { Link, router, usePage } from '@inertiajs/react';
import {
    CloudIcon,
    BookOpenIcon,
    DatabaseIcon,
    SofaIcon,
    SettingsIcon,
    BrickWallIcon,
    ChevronsUpDownIcon,
    GlobeIcon,
    HotelIcon,
    ImagesIcon,
    LayoutDashboardIcon,
    LogOutIcon,
    MonitorIcon,
    WrenchIcon,
    CrownIcon,
    MoonIcon,
    PaletteIcon,
    PuzzleIcon,
    ScrollTextIcon,
    ServerCogIcon,
    ServerIcon,
    ShieldCheckIcon,
    ShirtIcon,
    SunIcon,
    UserCogIcon,
    UsersIcon,
    type LucideIcon,
} from 'lucide-react';
import type { ReactNode } from 'react';

import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import {
    Sidebar,
    SidebarContent,
    SidebarFooter,
    SidebarGroup,
    SidebarGroupContent,
    SidebarGroupLabel,
    SidebarHeader,
    SidebarInset,
    SidebarMenu,
    SidebarMenuButton,
    SidebarMenuItem,
    SidebarProvider,
    SidebarTrigger,
} from '@/components/ui/sidebar';
import { DemoHeader } from '@/demo/header';
import { setAppearance, useAppearance, type Appearance } from '@/hooks/use-appearance';
import { useCan } from '@/hooks/use-can';
import type { AuthUser, Permission } from '@/types';

type NavItem = { title: string; href: string; icon: LucideIcon; permission?: Permission };

const navigation: { label: string; items: NavItem[] }[] = [
    {
        label: 'Hotel',
        items: [
            { title: 'Dashboard', href: '/', icon: LayoutDashboardIcon },
            { title: 'Settings', href: '/hotel', icon: SettingsIcon, permission: 'hotel.view' },
            { title: 'Furniture', href: '/furniture', icon: SofaIcon, permission: 'furniture.view' },
            { title: 'Catalogue', href: '/catalogue', icon: BookOpenIcon, permission: 'catalogue.view' },
            { title: 'Hotel roles', href: '/hotel-roles', icon: CrownIcon, permission: 'hotel_roles.view' },
            { title: 'Emulator', href: '/emulator', icon: ServerIcon, permission: 'emulator.view' },
            { title: 'Plugins', href: '/plugins', icon: PuzzleIcon, permission: 'plugins.view' },
            { title: 'Themes', href: '/themes', icon: PaletteIcon, permission: 'themes.view' },
            { title: 'Clothing', href: '/clothing', icon: ShirtIcon, permission: 'clothing.view' },
            { title: 'Assets', href: '/assets', icon: ImagesIcon, permission: 'assets.view' },
        ],
    },
    {
        label: 'Server',
        items: [
            { title: 'Server', href: '/server', icon: ServerCogIcon, permission: 'server.view' },
            { title: 'Database', href: '/database', icon: DatabaseIcon, permission: 'database.view' },
            { title: 'Web server', href: '/web-server', icon: GlobeIcon, permission: 'webserver.view' },
            { title: 'Firewall', href: '/firewall', icon: BrickWallIcon, permission: 'firewall.view' },
            { title: 'Maintenance', href: '/maintenance', icon: WrenchIcon, permission: 'maintenance.view' },
            { title: 'R2 backups', href: '/backups', icon: CloudIcon, permission: 'maintenance.view' },
        ],
    },
    {
        label: 'Access',
        items: [
            { title: 'Admins', href: '/admins', icon: UsersIcon, permission: 'admins.view' },
            { title: 'Roles', href: '/roles', icon: ShieldCheckIcon, permission: 'roles.manage' },
            { title: 'Audit log', href: '/audit', icon: ScrollTextIcon, permission: 'audit.view' },
        ],
    },
];

const demo = import.meta.env.MODE === 'demo';

function isCurrent(url: string, href: string) {
    const route = demo ? (new URLSearchParams(url.split('?')[1]).get('screen') ?? '/') : url;
    const path = route.split('?')[0];

    return href === '/' ? path === '/' : path === href || path.startsWith(`${href}/`);
}

export default function AppLayout({ children }: { children: ReactNode }) {
    const { url, props } = usePage();
    const can = useCan();
    const groups = navigation
        .map((group) => ({
            ...group,
            items: group.items.filter((item) => item.permission === undefined || can(item.permission)),
        }))
        .filter((group) => group.items.length > 0);

    return (
        <SidebarProvider>
            <Sidebar variant="inset" collapsible="icon">
                <SidebarHeader>
                    <SidebarMenu>
                        <SidebarMenuItem>
                            <SidebarMenuButton size="lg" render={<Link href="/" />}>
                                <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-sidebar-primary text-sidebar-primary-foreground">
                                    <HotelIcon className="size-4" />
                                </span>
                                <span className="grid leading-tight">
                                    <span className="truncate font-semibold">{props.name}</span>
                                    <span className="truncate text-xs text-sidebar-foreground/70">
                                        Hotel control panel
                                    </span>
                                </span>
                            </SidebarMenuButton>
                        </SidebarMenuItem>
                    </SidebarMenu>
                </SidebarHeader>
                <SidebarContent>
                    {groups.map((group) => (
                        <SidebarGroup key={group.label}>
                            <SidebarGroupLabel>{group.label}</SidebarGroupLabel>
                            <SidebarGroupContent>
                                <SidebarMenu>
                                    {group.items.map((item) => (
                                        <SidebarMenuItem key={item.href}>
                                            <SidebarMenuButton
                                                isActive={isCurrent(url, item.href)}
                                                aria-current={isCurrent(url, item.href) ? 'page' : undefined}
                                                tooltip={item.title}
                                                render={<Link href={item.href} prefetch={!demo} />}
                                            >
                                                <item.icon />
                                                <span>{item.title}</span>
                                            </SidebarMenuButton>
                                        </SidebarMenuItem>
                                    ))}
                                </SidebarMenu>
                            </SidebarGroupContent>
                        </SidebarGroup>
                    ))}
                </SidebarContent>
                <SidebarFooter>{props.auth.user && <AccountMenu user={props.auth.user} />}</SidebarFooter>
            </Sidebar>
            <SidebarInset className={isCurrent(url, '/catalogue') ? 'min-w-0' : undefined}>
                <header className="flex h-12 shrink-0 items-center px-3 md:px-4">
                    <SidebarTrigger className="-ml-1 text-muted-foreground" />
                    {demo && <DemoHeader />}
                </header>
                <div
                    className={cn(
                        'mx-auto w-full min-w-0 flex-1 px-4 pb-12 md:px-8',
                        isCurrent(url, '/catalogue') ? 'max-w-[1536px]' : 'max-w-5xl',
                    )}
                >
                    {children}
                </div>
            </SidebarInset>
        </SidebarProvider>
    );
}

function initials(name: string) {
    return name
        .split(/\s+/)
        .filter(Boolean)
        .slice(0, 2)
        .map((part) => part[0]?.toUpperCase())
        .join('');
}

function AccountMenu({ user }: { user: AuthUser }) {
    const appearance = useAppearance();

    return (
        <SidebarMenu>
            <SidebarMenuItem>
                <DropdownMenu>
                    <DropdownMenuTrigger
                        render={<SidebarMenuButton size="lg" className="data-popup-open:bg-sidebar-accent" />}
                    >
                        <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-sidebar-accent text-xs font-semibold text-sidebar-accent-foreground">
                            {initials(user.name)}
                        </span>
                        <span className="grid flex-1 leading-tight">
                            <span className="truncate font-medium">{user.name}</span>
                            <span className="truncate text-xs text-sidebar-foreground/70">{user.username}</span>
                        </span>
                        <ChevronsUpDownIcon className="ml-auto" />
                    </DropdownMenuTrigger>
                    <DropdownMenuContent side="top" align="start" className="w-(--anchor-width) min-w-56">
                        <DropdownMenuItem render={<Link href="/account" />}>
                            <UserCogIcon />
                            Account
                        </DropdownMenuItem>
                        <DropdownMenuSeparator />
                        <DropdownMenuRadioGroup
                            value={appearance}
                            onValueChange={(value) => setAppearance(value as Appearance)}
                        >
                            <DropdownMenuLabel className="text-xs font-normal text-muted-foreground">
                                Appearance
                            </DropdownMenuLabel>
                            <DropdownMenuRadioItem value="light">
                                <SunIcon />
                                Light
                            </DropdownMenuRadioItem>
                            <DropdownMenuRadioItem value="dark">
                                <MoonIcon />
                                Dark
                            </DropdownMenuRadioItem>
                            <DropdownMenuRadioItem value="system">
                                <MonitorIcon />
                                Same as my device
                            </DropdownMenuRadioItem>
                        </DropdownMenuRadioGroup>
                        <DropdownMenuSeparator />
                        <DropdownMenuItem onClick={() => router.post('/logout')}>
                            <LogOutIcon />
                            Log out
                        </DropdownMenuItem>
                    </DropdownMenuContent>
                </DropdownMenu>
            </SidebarMenuItem>
        </SidebarMenu>
    );
}
