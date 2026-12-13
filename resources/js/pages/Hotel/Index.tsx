import { useForm } from '@inertiajs/react';
import { Notice } from '@/components/hotel-editor';
import { PageHeader } from '@/components/page-header';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { useCan } from '@/hooks/use-can';

type Setting = { key: string; label: string; max: number; value: string };

export default function Index({ settings, problem }: { settings: Setting[] | null; problem: string | null }) {
    const can = useCan();
    return (
        <>
            <PageHeader
                title="Hotel settings"
                description="Change what players can do in your hotel. Save each setting separately."
            />
            {problem || !settings?.length ? (
                <Notice>{problem ?? 'No supported settings were found in this hotel.'}</Notice>
            ) : (
                <section className="divide-y rounded-xl border bg-card px-4 shadow-xs">
                    {settings.map((setting) => (
                        <SettingRow key={setting.key + setting.value} setting={setting} manage={can('hotel.manage')} />
                    ))}
                </section>
            )}
        </>
    );
}

function SettingRow({ setting, manage }: { setting: Setting; manage: boolean }) {
    const form = useForm({ key: setting.key, value: setting.value, previous: setting.value });
    const id = 'setting-' + setting.key;
    return (
        <form
            className="flex flex-wrap items-center justify-between gap-3 py-4 text-sm"
            onSubmit={(event) => {
                event.preventDefault();
                form.put('/hotel', { preserveScroll: true });
            }}
        >
            <label className="grid min-w-0 gap-1 font-medium" htmlFor={id}>
                {setting.label}
                <span className="font-mono text-xs font-normal wrap-anywhere text-muted-foreground">{setting.key}</span>
            </label>
            <div className="flex items-center gap-3">
                {setting.max === 1 ? (
                    <Switch
                        id={id}
                        disabled={!manage || form.processing}
                        checked={form.data.value === '1'}
                        onCheckedChange={(on) => form.setData('value', on ? '1' : '0')}
                    />
                ) : (
                    <Input
                        id={id}
                        disabled={!manage || form.processing}
                        type="number"
                        min={0}
                        max={setting.max}
                        required
                        value={form.data.value}
                        onChange={(event) => form.setData('value', event.target.value)}
                        className="w-32 tabular-nums max-sm:h-11"
                    />
                )}
                {manage && (
                    <Button className="max-sm:min-h-11" type="submit" disabled={!form.isDirty || form.processing}>
                        Save
                    </Button>
                )}
            </div>
            {form.hasErrors && (
                <p className="w-full text-destructive" role="alert">
                    {Object.values(form.errors)[0]}
                </p>
            )}
        </form>
    );
}
