// Server-rendered pages: the cg-component runtime (resources/js/cg, synced from the PHP repository).
import './cg-translations.js';
import { boot } from './cg/runtime.js';

if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => boot());
} else {
    boot();
}
