import { Pagination } from '@/components/pagination';
import { PageHeader } from '@/components/page-header';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import type { AuditEntry, Paginated } from '@/types';

type Props = { entries: Paginated<AuditEntry> };

const actions: Record<string, string> = {
    'hotel.update': 'Changed a hotel setting',
    'database.denied': 'Database request failed',
    'database.pending': 'Prepared a database change',
    'database.query': 'Ran a database query',
    'database.create': 'Created a database row',
    'database.edit': 'Changed a database value',
    'database.delete': 'Deleted a database row',
    'database.check': 'Checked a table',
    'database.analyze': 'Refreshed table statistics',
    'furniture.create': 'Added furniture',
    'furniture.update': 'Changed furniture',
    'furniture.import': 'Imported furniture from HabboAssets',
    'catalogue.page_create': 'Added a catalogue page',
    'catalogue.page_update': 'Changed a catalogue page',
    'catalogue.offer_create': 'Created a catalogue offer',
    'catalogue.offer_update': 'Changed a catalogue offer',
    'auth.login': 'Logged in',
    'auth.two_factor_policy': 'Changed the panel two-factor requirement',
    'auth.two_factor_enrolled': 'Set up two-factor authentication',
    'auth.two_factor_verified': 'Logged in with an authenticator',
    'auth.two_factor_recovered': 'Logged in with a recovery code',
    'auth.two_factor_denied': 'Failed two-factor verification',
    'auth.logout': 'Logged out',
    'account.password': 'Changed own password',
    'emulator.start': 'Started the emulator',
    'emulator.stop': 'Stopped the emulator',
    'emulator.restart': 'Restarted the emulator',
    'emulator.reload': 'Reloaded emulator data',
    'plugins.enable': 'Switched a plugin on',
    'plugins.disable': 'Switched a plugin off',
    'admins.create': 'Added an admin',
    'admins.update': 'Changed an admin',
    'admins.delete': 'Deleted an admin',
    'roles.create': 'Added a role',
    'roles.update': 'Changed a role',
    'roles.delete': 'Deleted a role',
    'maintenance.unconfirmed': 'Could not confirm maintenance started',
    'maintenance.check': 'Requested an update check',
    'maintenance.update': 'Requested a hotel update',
    'maintenance.backup': 'Requested a backup',
    'backups.delete': 'Deleted an R2 backup',
    'backups.restore': 'Requested an R2 backup restore',
    'maintenance.restore': 'Requested database recovery',
    'maintenance.assets': 'Requested asset recovery',
    'service.start': 'Started a service',
    'service.stop': 'Stopped a service',
    'service.restart': 'Restarted a service',
    'webserver.update': 'Changed the web server config',
    'webserver.site_create': 'Added a web server site',
    'webserver.site_delete': 'Deleted a web server site',
    'webserver.restore': 'Restored a web server config backup',
    'firewall.enable': 'Switched the firewall on',
    'firewall.disable': 'Switched the firewall off',
    'firewall.rule_create': 'Added a firewall rule',
    'firewall.rule_delete': 'Deleted a firewall rule',
    'asset.upload': 'Uploaded an asset',
    'asset.delete': 'Deleted an asset',
    'theme.upload': 'Uploaded a theme',
    'theme.delete': 'Deleted a theme',
    'theme.settings': 'Changed the theme settings',
    'clothing.upload': 'Uploaded clothing',
    'clothing.update': 'Changed clothing access',
    'clothing.sync': 'Imported clothing from HabboAssets',
    'client_plugin.upload': 'Uploaded a client plugin',
    'client_plugin.delete': 'Deleted a client plugin',
    'client_plugin.enable': 'Switched a client plugin on',
    'client_plugin.disable': 'Switched a client plugin off',
    'plugins.upload': 'Uploaded a server plugin',
    'plugins.delete': 'Deleted a server plugin',
};

const timeFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'medium' });

function formatTime(value: string) {
    const date = new Date(value);

    return Number.isNaN(date.getTime()) ? value : timeFormat.format(date);
}

export default function Index({ entries }: Props) {
    return (
        <>
            <PageHeader title="Audit log" description="Every change made in this panel, newest first." />
            {entries.data.length === 0 ? (
                <section className="rounded-xl border bg-card p-6 text-sm text-muted-foreground shadow-xs">
                    Nothing is logged yet.
                </section>
            ) : (
                <div className="rounded-xl border bg-card shadow-xs">
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>Time</TableHead>
                                <TableHead>Admin</TableHead>
                                <TableHead>Action</TableHead>
                                <TableHead>Target</TableHead>
                                <TableHead>IP address</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {entries.data.map((entry) => (
                                <TableRow key={entry.id}>
                                    <TableCell className="text-muted-foreground tabular-nums">
                                        <time dateTime={entry.created_at}>{formatTime(entry.created_at)}</time>
                                    </TableCell>
                                    <TableCell className="font-medium">{entry.username}</TableCell>
                                    <TableCell title={entry.action}>{actions[entry.action] ?? entry.action}</TableCell>
                                    <TableCell className="text-muted-foreground">{entry.target ?? '-'}</TableCell>
                                    <TableCell className="text-muted-foreground tabular-nums">
                                        {entry.ip ?? '-'}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                </div>
            )}
            <Pagination paginator={entries} noun="entries" />
        </>
    );
}
