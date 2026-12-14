import { useSyncExternalStore } from 'react';

export type Appearance = 'light' | 'dark' | 'system';

const STORAGE_KEY = 'appearance';
let demoAppearance: Appearance = 'system';
const listeners = new Set<() => void>();

function darkQuery() {
    return window.matchMedia('(prefers-color-scheme: dark)');
}

function readAppearance(): Appearance {
    if (import.meta.env.MODE === 'demo') return demoAppearance;
    const stored = window.localStorage.getItem(STORAGE_KEY);

    return stored === 'light' || stored === 'dark' ? stored : 'system';
}

function applyAppearance(appearance: Appearance) {
    const dark = appearance === 'dark' || (appearance === 'system' && darkQuery().matches);

    document.documentElement.classList.toggle('dark', dark);
    document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
}

function subscribe(listener: () => void) {
    const query = darkQuery();
    const onSystemChange = () => applyAppearance(readAppearance());

    listeners.add(listener);
    query.addEventListener('change', onSystemChange);

    return () => {
        listeners.delete(listener);
        query.removeEventListener('change', onSystemChange);
    };
}

export function setAppearance(appearance: Appearance) {
    if (import.meta.env.MODE === 'demo') {
        demoAppearance = appearance;
    } else if (appearance === 'system') {
        window.localStorage.removeItem(STORAGE_KEY);
    } else {
        window.localStorage.setItem(STORAGE_KEY, appearance);
    }

    applyAppearance(appearance);
    listeners.forEach((listener) => listener());
}

export function useAppearance(): Appearance {
    return useSyncExternalStore(subscribe, readAppearance, () => 'system');
}
