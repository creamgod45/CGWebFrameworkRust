import CGEvent from './Events/Event.js';
import { renderBlade } from './renderBlade.js';

/**
 * notify — toast / callout 通知系統
 *
 * 兩種渲染模式，payload 形狀與 App\Support\Notify 完全一致：
 *
 *   本地渲染（不打伺服器）
 *     const answer = await notify.callout('確定刪除？', c => c.danger().confirm().cancel());
 *     if (answer.key === 'confirm') { ... }
 *
 *   遠端渲染（走 render-blade，markup 由 Blade 產生）
 *     await notify.callout('確定刪除？', c => c.danger().confirm().cancel().remote());
 *
 * 伺服器 flash 的通知由 partials/notifications.blade.php 呼叫 notify.replay()。
 */

const TYPES = ['success', 'info', 'warning', 'danger'];

const ICONS = {
    success: 'M10 18a8 8 0 1 0 0-16 8 8 0 0 0 0 16Zm3.9-10.6a.75.75 0 0 0-1.2-.9l-3.2 4.4-1.7-1.7a.75.75 0 1 0-1.1 1.1l2.3 2.3c.3.3.9.3 1.1-.1l3.8-5.1Z',
    warning: 'M8.5 3.3c.7-1.2 2.3-1.2 3 0l5.6 9.7c.7 1.2-.2 2.7-1.5 2.7H4.4c-1.3 0-2.2-1.5-1.5-2.7l5.6-9.7ZM10 7a.75.75 0 0 0-.75.75v3a.75.75 0 0 0 1.5 0v-3A.75.75 0 0 0 10 7Zm0 7a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z',
    danger: 'M10 18a8 8 0 1 0 0-16 8 8 0 0 0 0 16ZM8.7 7.6a.75.75 0 0 0-1.1 1.1L8.9 10l-1.3 1.3a.75.75 0 1 0 1.1 1.1l1.3-1.3 1.3 1.3a.75.75 0 1 0 1.1-1.1L11.1 10l1.3-1.3a.75.75 0 0 0-1.1-1.1L10 8.9 8.7 7.6Z',
    info: 'M10 18a8 8 0 1 0 0-16 8 8 0 0 0 0 16ZM9.25 9a.75.75 0 0 1 1.5 0v4a.75.75 0 0 1-1.5 0V9ZM10 6a1 1 0 1 0 0 2 1 1 0 0 0 0-2Z',
};

/** 動作語意型別的預設值，對齊 App\Enums\NotifyAction */
const ACTION_DEFAULTS = {
    confirm: { style: 'primary', destructive: false },
    cancel: { style: 'ghost', destructive: false },
    rollback: { style: 'danger', destructive: true },
    abort: { style: 'danger', destructive: true },
    dismiss: { style: 'ghost', destructive: false },
    custom: { style: 'ghost', destructive: false },
};

const uid = () => 'ntf-' + Math.random().toString(36).slice(2, 10);

const label = (key) => window.__('view.notify.actions.' + key);

/**
 * 動作網址的 scheme 白名單，對齊 PHP 的 ActionBuilder::isSafeUrl()。
 *
 * submit() 會 location.assign(url) / form.action = url，`javascript:` 這類
 * scheme 等於直接執行程式碼。url 可能來自 data-notify-url（伺服器渲染的
 * markup）或呼叫端傳進來的字串，兩邊都當成不可信處理。
 */
function isSafeUrl(url) {
    const value = String(url == null ? '' : url).trim();

    // // 開頭是 protocol-relative，會被帶去外站
    if (value === '' || value.startsWith('//')) {
        return false;
    }

    // 沒有 scheme 時只收站內絕對路徑
    if (value.startsWith('/')) {
        return true;
    }

    try {
        const scheme = new URL(value, window.location.origin).protocol;

        return scheme === 'http:' || scheme === 'https:';
    } catch (error) {
        return false;
    }
}


/* ------------------------------------------------------------------ */
/* Builder：鏡像 PHP 的 NotifyBuilder / ActionBuilder                   */
/* ------------------------------------------------------------------ */

class ActionBuilder {
    constructor(key) {
        const preset = ACTION_DEFAULTS[key] || ACTION_DEFAULTS.custom;

        this.payload = {
            key: key,
            label: label(key),
            style: preset.style,
            destructive: preset.destructive,
            url: null,
            method: 'POST',
            event: null,
            params: {},
        };
    }

    label(text) { this.payload.label = text; return this; }
    style(style) { this.payload.style = style; return this; }
    primary() { return this.style('primary'); }
    danger() { return this.style('danger'); }
    ghost() { return this.style('ghost'); }
    url(url, method = 'POST') {
        if (!isSafeUrl(url)) {
            console.warn('notify：不接受這個動作網址', url);

            return this;
        }

        this.payload.url = url;
        this.payload.method = method.toUpperCase();

        return this;
    }

    event(name) { this.payload.event = name; return this; }
    params(params) { this.payload.params = params; return this; }
    destructive(flag = true) { this.payload.destructive = flag; return this; }

    toObject() { return { ...this.payload }; }
}

class NotifyBuilder {
    constructor(kind = 'toast', message = '') {
        this.payload = {
            id: uid(),
            kind: kind,
            type: 'info',
            title: null,
            message: message,
            timeout: kind === 'callout' ? 0 : 6000,
            delay: 0,
            dismissible: true,
            target: null,
            actions: [],
        };

        // 僅前端有意義的設定
        this.options = { remote: false };
    }

    id(id) { this.payload.id = id; return this; }
    type(type) { this.payload.type = TYPES.includes(type) ? type : 'info'; return this; }
    success() { return this.type('success'); }
    info() { return this.type('info'); }
    warning() { return this.type('warning'); }
    danger() { return this.type('danger'); }
    title(title) { this.payload.title = title; return this; }
    message(message) { this.payload.message = message; return this; }
    timeout(ms) { this.payload.timeout = ms; return this; }
    delay(ms) { this.payload.delay = Math.max(0, ms); return this; }

    /** 常駐不自動關閉；closeable=false 連關閉鈕都不給 */
    stay(closeable = true) { return this.timeout(0).dismissible(closeable); }
    sticky(closeable = true) { return this.stay(closeable); }
    dismissible(flag = true) { this.payload.dismissible = flag; return this; }
    closeable(flag = true) { return this.dismissible(flag); }
    target(selector) { this.payload.target = selector; return this; }

    /** 改由伺服器渲染 markup（走 render-blade） */
    remote(flag = true) { this.options.remote = flag; return this; }

    action(key, config) {
        const action = new ActionBuilder(key);

        if (typeof config === 'function') {
            config(action);
        } else if (config && typeof config === 'object') {
            Object.entries(config).forEach(([name, value]) => {
                if (typeof action[name] === 'function') {
                    Array.isArray(value) ? action[name](...value) : action[name](value);
                }
            });
        }

        this.payload.actions.push(action.toObject());

        return this;
    }

    confirm(config) { return this.action('confirm', config); }
    cancel(config) { return this.action('cancel', config); }
    rollback(config) { return this.action('rollback', config); }
    abort(config) { return this.action('abort', config); }
    dismiss(config) { return this.action('dismiss', config); }

    toObject() { return { ...this.payload }; }
}

/* ------------------------------------------------------------------ */
/* 本地渲染：鏡像 partials/notify/notification.blade.php               */
/* ------------------------------------------------------------------ */

function escape(text) {
    const div = document.createElement('div');
    div.textContent = text === null || text === undefined ? '' : String(text);
    return div.innerHTML;
}

function renderLocal(payload) {
    const danger = payload.type === 'danger';

    const actions = (payload.actions || []).map((action) => `
        <button type="button"
                class="cg-note-action is-${escape(action.style)}"
                data-notify-action="${escape(action.key)}"
                ${action.destructive ? 'data-notify-destructive="1"' : ''}
                ${action.url ? `data-notify-url="${escape(action.url)}"` : ''}
                data-notify-method="${escape(action.method || 'POST')}"
                ${action.event ? `data-notify-event="${escape(action.event)}"` : ''}
                data-notify-params='${escape(JSON.stringify(action.params || {}))}'
        >${escape(action.label)}</button>`).join('');

    return `
<div class="cg-note cg-note--${escape(payload.kind)} cg-note--${escape(payload.type)}"
     data-notify-id="${escape(payload.id)}"
     data-notify-kind="${escape(payload.kind)}"
     data-notify-timeout="${escape(payload.timeout)}"
     data-notify-delay="${escape(payload.delay || 0)}"
     role="${danger ? 'alert' : 'status'}"
     aria-live="${danger ? 'assertive' : 'polite'}">
    <svg class="cg-note-icon" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
        <path d="${ICONS[payload.type] || ICONS.info}"/>
    </svg>
    <div class="cg-note-body">
        ${payload.title ? `<p class="cg-note-title">${escape(payload.title)}</p>` : ''}
        <div class="cg-note-message">${escape(payload.message)}</div>
        ${actions ? `<div class="cg-note-actions">${actions}</div>` : ''}
    </div>
    ${payload.dismissible ? `<button type="button" class="cg-note-close" data-notify-action="dismiss"
        aria-label="${escape(label('dismiss'))}">&times;</button>` : ''}
</div>`;
}

/* ------------------------------------------------------------------ */
/* 遠端渲染：交給 render-blade                                          */
/* ------------------------------------------------------------------ */

function renderRemote(payload) {
    return renderBlade({
        name: 'App\\Http\\Controllers\\NotifyController',
        // 一律拿 HTML 回來自己放，不讓 renderBlade 決定位置
        method: 'components',
        target: '#cg-notify-staging',
        params: {
            // id 必須沿用本地這組：pending map 以它為鍵，
            // 讓伺服器另外產一組的話動作永遠 resolve 不了
            id: payload.id,
            kind: payload.kind,
            type: payload.type,
            title: payload.title || '',
            message: payload.message,
            timeout: payload.timeout,
            delay: payload.delay || 0,
            dismissible: payload.dismissible ? 1 : 0,
            // params.* 只能是純量，動作用 JSON 字串傳
            actions: JSON.stringify(payload.actions || []),
        },
    }).then(() => {
        const staging = document.querySelector('#cg-notify-staging');
        const node = staging ? staging.firstElementChild : null;

        if (node) {
            node.remove();
        }

        return node;
    });
}

/* ------------------------------------------------------------------ */
/* 容器與掛載                                                          */
/* ------------------------------------------------------------------ */

function stack() {
    let container = document.querySelector('.cg-note-stack');

    if (!container) {
        container = document.createElement('div');
        container.className = 'cg-note-stack';
        document.body.appendChild(container);
    }

    return container;
}

/** 遠端渲染需要一個暫存點，取回 node 後立刻移出 */
function staging() {
    let node = document.querySelector('#cg-notify-staging');

    if (!node) {
        node = document.createElement('div');
        node.id = 'cg-notify-staging';
        node.hidden = true;
        document.body.appendChild(node);
    }

    return node;
}

/** 待回答的通知：id → resolve */
const pending = new Map();

/** 由 PHP Component 直接輸出的 Toast，不需要 Promise answer，但共用相同堆疊與退場。 */
const staticNotifications = new WeakSet();

function mountStatic(node) {
    if (staticNotifications.has(node)) {
        return;
    }

    staticNotifications.add(node);
    const timeout = Math.max(0, Number(node.dataset.notifyTimeout) || 0);
    const delay = Math.max(0, Number(node.dataset.notifyDelay) || 0);
    node.remove();

    const show = () => {
        stack().appendChild(node);
        void node.offsetWidth;
        node.classList.add('is-visible');

        if (timeout > 0) {
            setTimeout(() => close(node, 'timeout'), timeout);
        }

        document.dispatchEvent(new CustomEvent('cg:notify:shown', {
            detail: { payload: null, node: node },
            bubbles: true,
        }));
    };

    delay > 0 ? setTimeout(show, delay) : show();
}

export function bindStaticNotifications(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    if (root.matches?.('[data-notify-static]')) {
        mountStatic(root);
    }

    root.querySelectorAll('[data-notify-static]').forEach((node) => mountStatic(node));
}

function mount(node, payload) {
    // callout 有 target 就插在該容器，否則跟 toast 一樣進右下角堆疊
    let host = payload.target ? document.querySelector(payload.target) : null;
    let inline = host !== null;

    if (payload.target && !host) {
        // 容器不存在就退回堆疊。訊息比版面位置重要，
        // 尤其這常是刪除確認 —— 直接不顯示等於功能消失
        console.warn('notify：找不到 target ' + payload.target + '，改用右下角堆疊');
        host = stack();
        inline = false;
    }

    if (!host) {
        host = stack();
    }

    inline ? host.prepend(node) : host.appendChild(node);

    // 強制 reflow 讓 transition 有起點，再切到可見狀態。
    // 不用 requestAnimationFrame —— 分頁在背景時 rAF 不會觸發，
    // 通知會卡在 opacity-0 等於沒出現。
    void node.offsetWidth;
    node.classList.add('is-visible');

    const answer = new Promise((resolve) => pending.set(payload.id, resolve));

    if (payload.timeout > 0) {
        setTimeout(() => close(node, 'timeout'), payload.timeout);
    }

    document.dispatchEvent(new CustomEvent('cg:notify:shown', {
        detail: { payload: payload, node: node },
        bubbles: true,
    }));

    return answer;
}

function close(node, key, action) {
    if (!node || !node.isConnected) {
        return;
    }

    const id = node.dataset.notifyId;

    node.classList.remove('is-visible');
    node.classList.add('is-leaving');

    // 等離場動畫，時間對齊 CSS 的 duration-200
    setTimeout(() => node.remove(), 200);

    const resolve = pending.get(id);

    if (resolve) {
        pending.delete(id);
        resolve({ key: key, action: action || null, id: id });
    }
}

/* ------------------------------------------------------------------ */
/* 動作處理：事件委派，本地與伺服器渲染的節點都吃得到                     */
/* ------------------------------------------------------------------ */

function handleAction(button) {
    const node = button.closest('.cg-note');
    const key = button.dataset.notifyAction;

    if (!node) {
        return;
    }

    if (key === 'dismiss' || key === 'cancel') {
        close(node, key);
        return;
    }

    const action = {
        key: key,
        url: button.dataset.notifyUrl || null,
        method: (button.dataset.notifyMethod || 'POST').toUpperCase(),
        event: button.dataset.notifyEvent || null,
        params: JSON.parse(button.dataset.notifyParams || '{}'),
    };

    // 破壞性動作要二次確認
    if (button.dataset.notifyDestructive === '1' && button.dataset.notifyArmed !== '1') {
        button.dataset.notifyArmed = '1';
        button.dataset.notifyLabel = button.textContent;
        button.textContent = window.__('view.notify.actions.confirm_again');
        setTimeout(() => {
            if (button.dataset.notifyArmed === '1') {
                button.dataset.notifyArmed = '0';
                button.textContent = button.dataset.notifyLabel;
            }
        }, 4000);
        return;
    }

    if (action.event) {
        window.fireEvent(action.event, button);
    }

    if (action.url) {
        submit(action);
        return;
    }

    close(node, key, action);
}

/** 有 url 的動作：整頁 POST，讓伺服器決定後續導向 */
function submit(action) {
    // dataset 來的 url 沒經過 builder，這裡是導航前最後一道
    if (!isSafeUrl(action.url)) {
        console.warn('notify：拒絕導向', action.url);

        return;
    }

    if (action.method === 'GET') {
        window.location.assign(action.url);
        return;
    }

    const form = document.createElement('form');
    form.method = 'POST';
    form.action = action.url;
    form.hidden = true;

    const add = (name, value) => {
        const input = document.createElement('input');
        input.type = 'hidden';
        input.name = name;
        input.value = value;
        form.appendChild(input);
    };

    add('_token', (document.querySelector('meta[name="csrf-token"]') || {}).content || '');

    // Laravel 靠 _method 做 PUT / PATCH / DELETE
    if (['PUT', 'PATCH', 'DELETE'].includes(action.method)) {
        add('_method', action.method);
    }

    Object.entries(action.params || {}).forEach(([name, value]) => add(name, value));

    document.body.appendChild(form);
    form.submit();
}

document.addEventListener('click', (e) => {
    const button = e.target.closest('[data-notify-action]');

    if (button) {
        e.preventDefault();
        handleAction(button);
    }
});

document.addEventListener('DOMContentLoaded', () => bindStaticNotifications(document));
document.addEventListener('cg:rendered', (event) => bindStaticNotifications(event.detail.root));

/* ------------------------------------------------------------------ */
/* 對外 API                                                            */
/* ------------------------------------------------------------------ */

function build(kind, message, config) {
    const builder = new NotifyBuilder(kind, message);

    if (typeof config === 'function') {
        config(builder);
    } else if (typeof config === 'string') {
        builder.type(config);
    } else if (config && typeof config === 'object') {
        Object.entries(config).forEach(([name, value]) => {
            if (name === 'actions') {
                (value || []).forEach((a) => typeof a === 'string' ? builder.action(a) : builder.action(a.key, a));
            } else if (typeof builder[name] === 'function') {
                builder[name](value);
            }
        });
    }

    return builder;
}

function show(builder) {
    const payload = builder.toObject();
    const remote = builder.options.remote;

    const wait = payload.delay > 0
        ? new Promise((resolve) => setTimeout(resolve, payload.delay))
        : Promise.resolve();

    return wait.then(() => {
        if (!remote) {
            const wrapper = document.createElement('div');
            wrapper.innerHTML = renderLocal(payload).trim();
            return mount(wrapper.firstElementChild, payload);
        }

        staging();

        return renderRemote(payload).then((node) => {
            if (!node) {
                throw new Error('notify：遠端渲染沒有回傳節點');
            }
            return mount(node, payload);
        });
    });
}

window.notify = {
    /** @returns {Promise<{key: string}>} 使用者選了哪個動作 */
    toast(message, config) {
        return show(build('toast', message, config));
    },

    callout(message, config) {
        return show(build('callout', message, config));
    },

    /** 直接餵 payload 陣列，伺服器 flash 的通知走這條 */
    replay(payloads) {
        return Promise.all((payloads || []).map((payload) => {
            const builder = new NotifyBuilder(payload.kind, payload.message);
            builder.payload = { ...builder.payload, ...payload };
            return show(builder);
        }));
    },

    /** 手動關掉某一則 */
    close(id) {
        close(document.querySelector('[data-notify-id="' + id + '"]'), 'dismiss');
    },

    /** 讓外部也能拿 builder 自己組 */
    make(kind = 'toast', message = '') {
        return new NotifyBuilder(kind, message);
    },
};

export default window.notify;
