import CGEvent from '../../cg/Events/Event.js';
import state from '../../cg/state.js';
import { permit } from '../../cg/renderObject.js';
import { renderBlade } from '../../cg/renderBlade.js';

/**
 * Notebook 小筆記的事件層。
 *
 *   noteFilter —— 篩選條件改變 → 重新要列表片段
 *   noteEdit   —— 把表單容器換成某一篇的編輯表單
 *   noteReset  —— 換回新增表單
 *   noteCount  —— 字數統計（衍生值，綁定層算不出來）
 *   noteDelete —— callout 二次確認後刪除
 *
 * 為什麼篩選要走事件而不是讓綁定自己發請求：
 *   render-blade 的 token 是一次性的，池子只有 16 個。搜尋框每打一個字
 *   就渲染一次的話，連打二十個字就把池子吃光，接著全部 419。
 *   這裡用 debounce 收斂成一次。
 */

const RESULTS_HOST = '#note-list-results';
const FORM_HOST = '#note-form-host';
const CONTROLLER = 'App\\Http\\Controllers\\NoteController';

const DEBOUNCE = 400;
let filterTimer = null;

/** 事件也照樣過允許清單，模板才會是真相 */
function store(element, action) {
    const { ok, name } = permit(element, action);

    return ok ? state.scope(name) : null;
}

function host(selector) {
    const node = document.querySelector(selector);

    if (!node) {
        console.warn('note：找不到 ' + selector);
    }

    return node;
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

/**
 * 重新要結果清單。
 *
 * 只換 #note-list-results，不換整個列表：
 *   - 篩選欄留在原地 → 搜尋框的焦點與游標位置不會掉
 *   - 列表 partial 不會在自己裡面再長一份自己
 *   - mode=results 的片段不含選單，components 模式塞進來剛好
 *
 * 條件從狀態讀，但**明挑**四個欄位 —— 不是把整包 state 倒過去。
 */
function reloadList(scope, element) {
    return renderBlade({
        name: CONTROLLER,
        method: 'components',
        target: RESULTS_HOST,
        params: {
            mode: 'results',
            keyword: scope.get('keyword', ''),
            notebook: scope.get('notebook', 0),
            archived: scope.get('archived', false) ? 1 : 0,
        },
        element: element,
    });
}

export const NoteFilterEvent = make('noteFilter', function (element) {
    const scope = store(element, 'state:write');

    if (!scope) {
        return null;
    }

    // 綁定層與這支事件掛在同一個元素上，CGEvent 先註冊 —— 這裡跑的時候
    // state 還是舊值。把使用者剛輸入的值先寫進去再讀，兩層才不會打架。
    const key = element.dataset.stateBind;

    if (key) {
        scope.set(key, element.type === 'checkbox' ? element.checked : element.value);
    }

    if (filterTimer) {
        clearTimeout(filterTimer);
    }

    // 回傳的 Promise 不等 debounce —— 事件本身立刻結束，避免按鈕被鎖住
    filterTimer = setTimeout(() => {
        filterTimer = null;
        reloadList(scope, element).catch(() => null);
    }, DEBOUNCE);

    return null;
});

export const NoteEditEvent = make('noteEdit', function (element) {
    if (!element.dataset.paramId) {
        console.warn('noteEdit：缺少 data-param-id');
        return null;
    }

    const container = host(FORM_HOST);

    if (!container) {
        return null;
    }

    this.lock(element, true);

    return renderBlade({
        name: container.dataset.renderName,
        method: 'components',
        target: FORM_HOST,
        params: { id: element.dataset.paramId, mode: 'form' },
        element: element,
    }).then((root) => {
        container.scrollIntoView({ behavior: 'smooth', block: 'start' });
        container.querySelector('[name="title"]')?.focus();

        return root;
    }).finally(() => this.lock(element, false));
});

export const NoteResetEvent = make('noteReset', function (element) {
    const container = host(FORM_HOST);

    if (!container) {
        return null;
    }

    // 新增表單使用固定命名空間；取消編輯應回到空白表單，不接回舊草稿。
    state.scope('noteForm:new').clear();

    return renderBlade({
        name: container.dataset.renderName,
        method: 'components',
        target: FORM_HOST,
        params: { mode: 'form' },
        element: element,
        force: true,
    });
});

/**
 * 字數統計。
 *
 * display 這種衍生值綁定層算不出來（屬性裡沒有運算式），所以由事件算完
 * 寫回狀態，再由 data-state-text 顯示。
 */
export const NoteCountEvent = make('noteCount', function (element) {
    const scope = store(element, 'state:write');

    if (!scope) {
        return null;
    }

    scope.set('bodyCount', element.value.length);

    return element.value.length;
});

/**
 * 刪除：callout 二次確認。
 *
 * 沿用 customerDelete 的作法 —— notify 的 abort 動作會自己組一個帶 CSRF
 * 的表單送出，前端不重寫一次 POST，也就不會漏掉 token。
 * 送出後是整頁導向（controller 回 redirect），所以不需要自己重載列表；
 * 也因為是整頁導向，這一頁的客戶端狀態會全部歸零 —— 篩選條件會回到預設。
 */
export const NoteDeleteEvent = make('noteDelete', function (element) {
    const url = element.dataset.url;

    if (!url) {
        console.warn('noteDelete：缺少 data-url');
        return null;
    }

    return window.notify.callout(
        window.__('note.confirm_delete', { title: element.dataset.title || '' }),
        (c) => {
            c.danger()
                .title(window.__('note.delete'))
                .abort((a) => a.label(window.__('note.delete')).url(url))
                .cancel();

            if (element.dataset.notifyTarget) {
                c.target(element.dataset.notifyTarget);
            }
        }
    );
});
