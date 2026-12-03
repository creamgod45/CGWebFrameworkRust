import inertia from '@inertiajs/vite';
import tailwindcss from '@tailwindcss/vite';
import { wgslVitePlugin } from '@vgpu/wgsl/loader-vite';
import react from '@vitejs/plugin-react';
import laravel from 'laravel-vite-plugin';
import { defineConfig, lazyPlugins } from 'vite-plus';

export default defineConfig({
    lint: {
        ignorePatterns: [
            'public/**',
            'bootstrap/ssr/**',
            'storage/**',
            'target/**',
            'resources/js/cg/**',
            'resources/js/php-app/**',
            'resources/js/domTransport/**',
        ],
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        // Verbatim copies from the PHP repository (scripts/sync-php-assets.py)...
        ignorePatterns: [
            '**/*.md',
            'resources/views/**',
            'resources/css/cg-component.css',
            'resources/js/cg/**',
            'resources/js/php-app/**',
            'resources/js/domTransport/**',
            'resources/css/php-app.css',
            'resources/js/cg-lang.json',
            'crates/*/tests/fixtures/**',
        ],
    },
    plugins: lazyPlugins(() => [
        laravel({
            input: [
                'resources/js/app.tsx',
                'resources/css/site.css',
                'resources/js/site.js',
                // DOM transport 實驗頁各自載入（PHP vite.config 的兩個 entry）
                'resources/js/domTransport/benchmark-page.js',
                'resources/js/domTransport/pos-page.js',
            ],
            refresh: ['resources/views/**'],
            // The Rust server uses HTTP by default.
            detectTls: false,
        }),
        inertia(),
        react(),
        tailwindcss(),
        wgslVitePlugin(),
    ]),
    server: {
        host: 'localhost',
        // The app writes to storage/ and Cargo to target/: neither is a change to the frontend.
        watch: { ignored: ['**/storage/**', '**/target/**'] },
    },
});
