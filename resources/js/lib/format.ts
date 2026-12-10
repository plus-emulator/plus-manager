const units = ['B', 'KB', 'MB', 'GB', 'TB'];

export function formatBytes(bytes: number) {
    let value = bytes;
    let unit = 0;

    while (value >= 1024 && unit < units.length - 1) {
        value /= 1024;
        unit += 1;
    }

    return `${value >= 10 || unit === 0 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}

export function formatUptime(seconds: number) {
    const days = Math.floor(seconds / 86_400);
    const hours = Math.floor((seconds % 86_400) / 3_600);
    const minutes = Math.floor((seconds % 3_600) / 60);

    if (days > 0) {
        return `${days} ${days === 1 ? 'day' : 'days'}, ${hours} h`;
    }

    return hours > 0 ? `${hours} h ${minutes} min` : `${minutes} min`;
}

const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });

export function formatUnixTime(seconds: number) {
    return dateFormat.format(new Date(seconds * 1000));
}
