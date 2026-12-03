// window.trans / window.__ for the cg-component runtime. Imported before it, so the globals exist
// while its modules load.
import translations from './cg-lang.json';

/**
 * window.trans / window.__ as the PHP layout's partials/translations.blade.php defines them: the
 * runtime reads its messages through __('linker.…') and __('view.notify.…').
 * <html lang="zh-Hant"> picks zh_TW; unknown languages fall back to zh_TW.
 */
const locales = { 'zh-Hant': 'zh_TW', 'zh-TW': 'zh_TW', 'zh-HK': 'zh-HK', en: 'en' };
const lang = document.documentElement.lang || '';
const locale = locales[lang] ?? locales[lang.split('-')[0]] ?? 'zh_TW';

// Pages on the PHP-style layout (layouts/base-ui.html) already printed every group the page needs
// (partials/translations.html); only fill in for pages without it.
if (window.trans === undefined) {
    window.locale = locale;
    window.trans = translations[locale] ?? translations.zh_TW;
}
window.__ ??= (key, replace) => {
    const line = String(key)
        .split('.')
        .reduce(
            (carry, segment) => (carry === null || typeof carry !== 'object' ? null : (carry[segment] ?? null)),
            window.trans,
        );

    if (typeof line !== 'string') {
        return key;
    }

    return Object.entries(replace || {}).reduce((carry, [name, value]) => carry.replaceAll(':' + name, value), line);
};
