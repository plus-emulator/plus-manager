import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite-plus';

const version = /^version = "([^"]+)"/m.exec(readFileSync(new URL('./Cargo.toml', import.meta.url), 'utf8'))?.[1];
if (!version) throw new Error('Missing Plus Manager version in Cargo.toml');

export default defineConfig({
    define: { 'import.meta.env.VITE_MANAGER_VERSION': JSON.stringify(version) },
    root: 'demo',
    base: './',
    publicDir: 'public',
    resolve: { alias: { '@': fileURLToPath(new URL('./resources/js', import.meta.url)) } },
    plugins: [react(), tailwindcss()],
    build: { outDir: '../dist/demo', emptyOutDir: true },
});
