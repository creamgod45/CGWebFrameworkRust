import CGEvent from '../../cg/Events/Event.js';

/**
 * SelectLanguage — 切換介面語系
 *
 * 觸發：<select data-cg-event="selectLanguage" data-url="...">
 * 純導頁：伺服器寫進 session 後導回原頁，不需要 fetch / CSRF / 錯誤處理。
 */
function SelectLanguage() {
    CGEvent.call(this, SelectLanguage.eventName);
}

SelectLanguage.eventName = 'selectLanguage';

// Prototype 與繼承
SelectLanguage.prototype = Object.create(CGEvent.prototype);
SelectLanguage.prototype.constructor = SelectLanguage;

SelectLanguage.prototype.handle = function (element) {
    const locale = element.value;

    // 選到目前語系就不用重整
    if (!locale || locale === window.locale) {
        return null;
    }

    const url = (element.dataset.url || '').replace('__locale__', encodeURIComponent(locale));

    if (!url) {
        console.warn('SelectLanguage：缺少 data-url');
        return null;
    }

    this.lock(element, true);
    window.location.assign(url);

    return locale;
};

CGEvent.register(SelectLanguage);

export default SelectLanguage;
