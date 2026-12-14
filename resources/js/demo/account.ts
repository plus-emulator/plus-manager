import { dashboard } from './services';
import type { DemoPage, DemoRequest } from './types';

let session: 'active' | 'signed-out' | 'setup' | 'challenge' = 'active';
let required = false;
let codes: Set<string> | undefined;
const sampleCode = '123456';

export function signedIn(): boolean {
    return session === 'active';
}

function settings(status?: string): DemoPage {
    return { component: 'Account/Edit', url: '/account', props: { twoFactorRequired: required }, status };
}

function verification(): DemoPage {
    return {
        component: 'Auth/TwoFactor',
        url: '/two-factor',
        props: {
            setup: session === 'setup' ? { secret: 'DEMO-ONLY', qr: '' } : null,
            demoCodes: [sampleCode, ...(codes ?? [])],
        },
    };
}

function verify(code: unknown): DemoPage {
    if (session === 'setup' && code === sampleCode) {
        codes = new Set(Array.from({ length: 8 }, (_, i) => 'DEMO-CODE-0' + (i + 1)));
        session = 'active';
        return {
            component: 'Auth/RecoveryCodes',
            url: '/two-factor/recovery-codes',
            props: { codes: [...codes] },
            status: 'Two-factor authentication enabled for the demo owner.',
        };
    }
    if (session === 'challenge' && typeof code === 'string' && (code === sampleCode || codes?.delete(code))) {
        session = 'active';
        return { ...dashboard(), status: code === sampleCode ? 'Login verified.' : 'Recovery code used.' };
    }
    return { ...verification(), errors: { code: 'Choose a valid sample code.' } };
}

export function account({ path, method, data }: DemoRequest): DemoPage | undefined {
    if (path === '/logout' && method === 'post') {
        session = 'signed-out';
        return { component: 'Auth/Login', url: '/login', props: {}, status: 'Logged out of the demo.' };
    }
    if (session === 'signed-out') {
        if (path !== '/login' || method !== 'post') {
            return { component: 'Auth/Login', url: '/login', props: {} };
        }
        session = codes ? 'challenge' : required ? 'setup' : 'active';
        return session === 'active' ? { ...dashboard(), status: 'Logged in to the demo.' } : verification();
    }
    if (session !== 'active') {
        return path === '/two-factor' && method === 'post' ? verify(data.code) : verification();
    }
    if (path === '/account' && method === 'get') return settings();
    if (path === '/account/two-factor' && method === 'put') {
        required = data.required === '1';
        if (required && !codes) {
            session = 'setup';
            return { ...verification(), status: 'Two-factor authentication is now required.' };
        }
        return settings('Two-factor policy updated.');
    }
    if (path === '/login' || path === '/two-factor' || path === '/two-factor/recovery-codes') return dashboard();
}
