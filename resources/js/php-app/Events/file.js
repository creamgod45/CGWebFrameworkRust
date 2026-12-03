import CGEvent from '../../cg/Events/Event.js';
import { swapPage } from '../navigate.js';
import { renderBlade } from '../../cg/renderBlade.js';

/**
 * 檔案頁的事件。結構與 customer.js 一一對應：
 *
 *   fileView   —— page 模式換到明細頁
 *   fileIndex  —— page 模式換回列表
 *   fileEdit   —— 向伺服器要編輯表單並換掉容器
 *   fileReset  —— 換回上傳表單
 *   fileSave   —— 送出改名
 *   fileDelete —— callout 二次確認後刪除
 *
 * 差別：沒有 fileCreate。檔案是 FileDrop 的 complete 端點建立的，
 * 不經過這個表單 —— 同一份資料只該有一條建立路徑。
 */

const HOST = '#file-form-host';

const host = () => document.querySelector(HOST);

function swapForm(params, force = false) {
    const container = host();

    if (!container) {
        console.warn('file：找不到 ' + HOST);
        return Promise.resolve(null);
    }

    return renderBlade({
        name: container.dataset.renderName,
        method: 'components',
        target: HOST,
        params: params,
        element: container,
        force: force,
    }).then((root) => {
        container.scrollIntoView({ behavior: 'smooth', block: 'start' });
        container.querySelector('[name="original_name"]')?.focus();

        return root;
    });
}

/* ------------------------------------------------------------------ */

function make(name, handle) {
    function Event() {
        CGEvent.call(this, name);
    }

    Event.eventName = name;
    Event.prototype = Object.create(CGEvent.prototype);
    Event.prototype.constructor = Event;
    Event.prototype.handle = handle;

    CGEvent.register(Event);

    return Event;
}

/* 換頁 ------------------------------------------------------------- */

export const FileViewEvent = make('fileView', function (element) {
    if (!element.dataset.paramId) {
        console.warn('fileView：缺少 data-param-id');
        return null;
    }

    return swapPage(element, { id: element.dataset.paramId, mode: 'page' });
});

export const FileIndexEvent = make('fileIndex', function (element) {
    return swapPage(element, { mode: 'list' });
});

/* 表單 ------------------------------------------------------------- */

export const FileEditEvent = make('fileEdit', function (element) {
    const id = element.dataset.paramId;

    if (!id) {
        console.warn('fileEdit：缺少 data-param-id');
        return null;
    }

    this.lock(element, true);

    return swapForm({ id: id }).finally(() => this.lock(element, false));
});

export const FileResetEvent = make('fileReset', function (element) {
    this.lock(element, true);

    // 不帶 id 就是上傳模式
    return swapForm({}, true).finally(() => this.lock(element, false));
});

/* 送出 ------------------------------------------------------------- */

export const FileSaveEvent = make('fileSave', function (element) {
    const form = this.form(element);

    if (!form) {
        console.warn('fileSave：找不到 form');
        return null;
    }

    this.clearErrors(form);

    const name = (new FormData(form).get('original_name') || '').toString().trim();

    if (!name) {
        this.renderErrors(form, { original_name: window.__('file.validation.name') });
        return null;
    }

    // 與 customerSave 同理：fetch 送出不會觸發原生 submit，
    // FileDrop 的 guard 要手動派事件才跑得到
    if (!this.guardSubmit(form)) {
        return null;
    }

    this.lock(element, true);

    return this.post(form.action, this.payload(form)).then((response) => {
        this.lock(element, false);

        if (response?.redirected) {
            window.location.assign(response.url);
        } else {
            window.location.reload();
        }

        return response;
    });
});

/* 刪除 ------------------------------------------------------------- */

export const FileDeleteEvent = make('fileDelete', function (element) {
    const url = element.dataset.url;
    const name = element.dataset.name || '';

    if (!url) {
        console.warn('fileDelete：缺少 data-url');
        return null;
    }

    // notify 的 url 動作會自己組帶 CSRF 的表單送出。
    // abort 是破壞性語意，按鈕要按兩次才會真的執行。
    return window.notify.callout(
        window.__('file.confirm_delete', { name: name }),
        (c) => {
            c.danger()
                .title(window.__('file.delete'))
                .abort((a) => a.label(window.__('file.delete')).url(url))
                .cancel();

            if (element.dataset.notifyTarget) {
                c.target(element.dataset.notifyTarget);
            }
        }
    );
});
