// Server-rendered pages: the cg-component runtime (resources/js/cg, synced from the PHP repository).
import './cg-translations.js';
import { boot } from './cg/runtime.js';
// PHP 端的業務事件與 FileDrop（scripts/sync-php-assets.py 同步），要在 boot() 之前註冊
import './php-app/index.js';

if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => boot());
} else {
    boot();
}
