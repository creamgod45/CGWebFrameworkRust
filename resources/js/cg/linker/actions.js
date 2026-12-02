import state from '../state.js';
import { renderBlade, bindState } from '../renderBlade.js';
import { repeat } from './refDom.js';

/**
 * Linker 的動作註冊表。
 *
 * **這份檔案就是「伺服器最多能叫瀏覽器做什麼」的完整答案。**
 * 伺服器送的是 { fn: 'dom.scrollTo', args: {...} }，這裡查表執行 ——
 * 沒有 eval、沒有字串拼接、CSP 不需要 unsafe-eval。
 *
 * 新增能力 = 在這裡註冊一支具名函式，並在 LinkerServiceProvider 用
 * LinkerAction::define() 登記參數規格（PHP 端才能在開發期擋下打錯字）。
 * 這個摩擦力是刻意的：能力清單要小到一個人看得完。
 *
 */
const registry = new Map();

export function register(name, fn) {
    if (registry.has(name)) {
        console.warn('linker.actions：重複註冊 ' + name);
    }

    registry.set(name, fn);
}

export function has(name) {
    return registry.has(name);
}

export function run(name, args, context) {
    const fn = registry.get(name);

    if (!fn) {
        return Promise.reject(new Error('沒有註冊的 linker 動作：' + name));
    }

    return Promise.resolve(fn(args || {}, context || {}));
}

/**
 * 選擇器限制在掛載點內。
 *
 * 不限制的話，伺服器可以操作頁面上任何節點 —— 那等於把整頁的控制權
 * 交給某一個元件。要跨出去必須另外開一個明確的動作。
 */
export function within(context, selector) {
    const root = context.host || document;

    return root.querySelector(selector);
}

/* DOM ---------------------------------------------------------------- */

register('dom.scrollTo', (args, context) => {
    within(context, args.target)?.scrollIntoView({ behavior: 'smooth', block: 'start' });
});

register('dom.class', (args, context) => {
    const node = within(context, args.target);

    node?.classList.toggle(args.class, args.on !== false);
});

/* 表單 ---------------------------------------------------------------- */

register('form.focus', (args, context) => {
    within(context, args.target)?.focus();
});

register('form.reset', (args, context) => {
    const node = within(context, args.target || 'form');

    if (node && typeof node.reset === 'function') {
        node.reset();
    }
});

/* 客戶端狀態 ----------------------------------------------------------- */

register('state.set', (args) => {
    state.scope(args.scope).set(args.key, args.value);
});

/**
 * 清掉某個命名空間。存檔成功後清表單草稿就是靠這個 ——
 * note 那邊要每個模組自己記得 clear()，現在伺服器一句話解決。
 */
register('state.clear', (args) => {
    state.scope(args.scope).clear();
});

/* 渲染：交給 renderBlade ---------------------------------------------- */

/**
 * linker 決定「要重畫哪一塊、帶什麼參數」，HTML 仍然由 renderBlade 運輸。
 * 兩套不重疊：一個管業務往返，一個管 HTML。
 */
register('render.fragment', (args) => renderBlade({
    name: args.name,
    method: 'components',
    target: args.target,
    params: args.params || {},
    force: args.fresh === true,
}));

/**
 * 整頁換頁（renderBlade 的 page 模式）。
 * 明細頁刪掉資料之後要回列表 —— 那一頁沒有 #customer-list-results 可以重畫。
 */
register('render.page', (args) => renderBlade({
    name: args.name,
    method: 'page',
    params: args.params || {},
    url: args.url || undefined,
}));

/* UI ------------------------------------------------------------------ */

register('ui.toast', (args) => {
    if (window.notify?.toast) {
        window.notify.toast(args.message, (t) => {
            if (args.level === 'error') { t.danger(); } else if (args.level === 'warning') { t.warning(); } else { t.success(); }
        });

        return;
    }

    console.info('[linker]', args.level || 'info', args.message);
});

/**
 * 二次確認。回 Promise<boolean>，pipeline 會等它。
 *
 * 走 notify 的 callout：跟改成 linker 之前的刪除流程長得一樣 ——
 * danger 樣式、標題、破壞性動作要按兩次、可以指定插在哪個容器。
 * notify.callout() 本來就回一個 Promise，resolve 出來的 key 是使用者
 * 按了哪一顆，所以這裡只要把它翻成布林。
 *
 * destructive 用 abort 而不是 confirm：abort 是 danger + 需要二次按下，
 * 刪除這種不可復原的動作應該多那一下。
 */
register('ui.confirm', (args) => {
    if (! window.notify?.callout) {
        // notify 還沒載入時的退路，至少不會靜默通過
        return Promise.resolve(window.confirm(args.message));
    }

    return window.notify.callout(args.message, (c) => {
        if (args.level === 'danger' || args.destructive) {
            c.danger();
        }

        if (args.title) {
            c.title(args.title);
        }

        const label = (a) => {
            if (args.label) {
                a.label(args.label);
            }
        };

        // 不給 url：讓 notify 直接 resolve，POST 由 linker 自己送
        if (args.destructive) {
            c.abort(label);
        } else {
            c.confirm(label);
        }

        c.cancel();

        if (args.target) {
            c.target(args.target);
        }
    }).then((answer) => answer.key === 'confirm' || answer.key === 'abort');
});

/* 參考結構複製 ------------------------------------------------------- */

/**
 * 複製頁面上的參考結構（data-linker-ref-dom），用 items 的每一筆填好 %欄位% 後貼回去。
 * 伺服器只送資料不送 HTML。填值不經過 HTML 解析器，XSS 的處理見 refDom.js。
 *
 * 貼上的節點沒有事件 —— 派 cg:rendered 讓 linker 與其他元件重新掃描。
 */
register('dom.repeat', (args, context) => {
    const root = context.host || document;
    const clones = repeat(args, root);

    clones.forEach((node) => {
        // data-state-* 不聽 cg:rendered（renderBlade 是直接呼叫），這裡要自己綁，
        // 不然列上的 @modalOpen 這類按鈕在第一次載入能用、dom.repeat 之後就失效
        bindState(node);

        document.dispatchEvent(new CustomEvent('cg:rendered', {
            detail: { root: node },
            bubbles: true,
        }));
    });

    return clones.length;
});

export default { register, has, run, within };
