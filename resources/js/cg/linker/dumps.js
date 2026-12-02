/**
 * Linker 回應裡的 dump() / dd() 顯示層。
 *
 * 伺服器（LinkerDumps）把 Laravel 的除錯框放在回應的 debug 欄位：
 *
 *   debug: { head, dumps: [{ html, text, source, label }], dropped }
 *
 * 顯示原則：**除錯工具本身不能讓頁面出錯。**
 *
 *   - 每一筆回應的 dump 放進一個 sandbox iframe（allow-scripts，沒有
 *     allow-same-origin）。Symfony 的 Sfdump 腳本與樣式只在 iframe 裡跑，
 *     碰不到頁面的 DOM、全域變數與 CSS，頁面也不會被它的 <style> 污染
 *   - 欄位形狀不對就整筆略過，不丟例外
 *   - 只在 <meta name="app-debug" content="1"> 時顯示；伺服器在正式環境本來就不送
 *   - console 另外印一份純文字，面板被關掉也查得到
 */

const MAX_ENTRIES = 10;
const PANEL_ID = 'cg-linker-dumps';

let sequence = 0;
let listening = false;
const frames = new Map();

function isString(value) {
    return typeof value === 'string';
}

/**
 * 驗證並正規化 payload.debug。形狀不對回 null。
 *
 * @returns {{ head: string, dumps: Array<{html: string, text: string, source: string|null, label: string|null}>, dropped: number } | null}
 */
export function extractDebug(payload) {
    const debug = payload && typeof payload === 'object' ? payload.debug : null;

    if (!debug || typeof debug !== 'object' || !Array.isArray(debug.dumps)) {
        return null;
    }

    const dumps = debug.dumps
        .filter((item) => item && typeof item === 'object' && (isString(item.html) || isString(item.text)))
        .map((item) => ({
            html: isString(item.html) ? item.html : '',
            text: isString(item.text) ? item.text : '',
            source: isString(item.source) ? item.source : null,
            label: isString(item.label) ? item.label : null,
        }));

    if (dumps.length === 0) {
        return null;
    }

    return {
        head: isString(debug.head) ? debug.head : '',
        dumps,
        dropped: Number.isInteger(debug.dropped) && debug.dropped > 0 ? debug.dropped : 0,
    };
}

/**
 * iframe 的完整文件。最後那段腳本把高度回報給父頁面
 * （sandbox 沒有 same-origin，父頁面讀不到 iframe 的 DOM，只能靠 postMessage）。
 */
export function buildSrcdoc(debug, frameId) {
    const items = debug.dumps.map((dump) => {
        const label = dump.label
            ? '<div class="cg-label">' + escapeHtml(dump.label) + '</div>'
            : '';
        const body = dump.html || '<pre class="cg-text">' + escapeHtml(dump.text) + '</pre>';

        return '<section>' + label + body + '</section>';
    }).join('');

    const dropped = debug.dropped
        ? '<p class="cg-dropped">另有 ' + debug.dropped + ' 筆 dump 超過上限未送出</p>'
        : '';

    return '<!doctype html><html><head><meta charset="utf-8"><base target="_blank">'
        + '<style>'
        + 'html,body{margin:0;background:#18171B;color:#FF8400;font:12px Menlo,Monaco,Consolas,monospace}'
        + 'section{border-bottom:1px solid #2c2b31}'
        + 'pre.sf-dump{margin:0!important;border-radius:0!important}'
        + '.cg-label{padding:4px 8px 0;color:#56DB3A}'
        + '.cg-text{margin:0;padding:5px 8px;white-space:pre-wrap;word-break:break-all}'
        + '.cg-dropped{margin:0;padding:6px 8px;color:#B729D9}'
        + '</style>'
        + debug.head
        + '</head><body>'
        + items
        + dropped
        + '<script>(function(){var id=' + JSON.stringify(String(frameId)) + ';'
        + 'function post(){try{parent.postMessage({cgLinkerDump:id,height:document.body.getBoundingClientRect().height},"*")}catch(e){}}'
        + 'addEventListener("load",post);document.addEventListener("click",function(){setTimeout(post,0)});'
        + 'if(window.ResizeObserver){new ResizeObserver(post).observe(document.body)}post()})()</script>'
        + '</body></html>';
}

export function escapeHtml(value) {
    return String(value)
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;');
}

/** 面板標題：alias.method · 時間 · 是否被 dd 中斷 */
export function describeCall(payload, context = {}) {
    const parts = [];
    const name = [context.alias, context.method].filter(Boolean).join('.');

    if (name) {
        parts.push(name);
    }

    parts.push(new Date().toLocaleTimeString());

    if (payload && payload.kind === 'debug') {
        parts.push('dd() 中斷');
    }

    return parts.join(' · ');
}

/** console 純文字版：面板關掉、或 iframe 被瀏覽器擋掉時的備援 */
export function logDumps(debug, title, logger = console) {
    if (typeof logger.groupCollapsed === 'function') {
        logger.groupCollapsed('%c[linker dump] ' + title, 'color:#2563eb;font-weight:600');
    }

    debug.dumps.forEach((dump) => {
        const where = dump.source ? ' (' + dump.source + ')' : '';
        const label = dump.label ? dump.label + ': ' : '';

        logger.log(label + dump.text + where);
    });

    if (debug.dropped) {
        logger.log('另有 ' + debug.dropped + ' 筆 dump 超過上限未送出');
    }

    if (typeof logger.groupEnd === 'function') {
        logger.groupEnd();
    }
}

/**
 * 進入點。linker.js 在每一次收到回應時呼叫，任何錯誤都吞掉只留 warning。
 *
 * @returns {boolean} 有沒有顯示東西
 */
export function presentDumps(payload, context = {}, { debugEnabled = false, doc = globalThis.document, logger = console } = {}) {
    try {
        if (!debugEnabled) {
            return false;
        }

        const debug = extractDebug(payload);

        if (!debug) {
            return false;
        }

        const title = describeCall(payload, context);

        logDumps(debug, title, logger);

        if (doc && typeof doc.createElement === 'function' && doc.body) {
            mountEntry(doc, debug, title);
        }

        return true;
    } catch (error) {
        logger.warn?.('linker dump 顯示失敗', error);

        return false;
    }
}

/* DOM ---------------------------------------------------------------- */

function panel(doc) {
    let root = doc.getElementById(PANEL_ID);

    if (root) {
        root.hidden = false;

        return root;
    }

    root = doc.createElement('aside');
    root.id = PANEL_ID;
    root.className = 'cg-dump-panel';
    root.setAttribute('role', 'region');
    root.setAttribute('aria-label', 'Linker dump');

    const bar = doc.createElement('div');
    bar.className = 'cg-dump-panel-bar';

    const title = doc.createElement('strong');
    title.textContent = 'Linker dump';

    const toggle = button(doc, '收合', () => {
        const collapsed = root.classList.toggle('is-collapsed');

        toggle.textContent = collapsed ? '展開' : '收合';
        toggle.setAttribute('aria-expanded', String(!collapsed));
    });
    toggle.setAttribute('aria-expanded', 'true');

    const clear = button(doc, '清除', () => {
        list.querySelectorAll('iframe').forEach((frame) => frames.delete(frame.dataset.frameId));
        list.replaceChildren();
        root.hidden = true;
    });

    bar.append(title, toggle, clear);

    const list = doc.createElement('div');
    list.className = 'cg-dump-panel-list';

    root.append(bar, list);
    doc.body.appendChild(root);

    listen(doc);

    return root;
}

function button(doc, text, onClick) {
    const node = doc.createElement('button');

    node.type = 'button';
    node.className = 'cg-dump-panel-button';
    node.textContent = text;
    node.addEventListener('click', onClick);

    return node;
}

function mountEntry(doc, debug, title) {
    const root = panel(doc);
    const list = root.querySelector('.cg-dump-panel-list');
    const frameId = 'd' + (++sequence);

    const entry = doc.createElement('section');
    entry.className = 'cg-dump-entry';

    const heading = doc.createElement('p');
    heading.className = 'cg-dump-entry-title';
    heading.textContent = title;

    const frame = doc.createElement('iframe');
    frame.className = 'cg-dump-entry-frame';
    frame.title = 'dump：' + title;
    frame.dataset.frameId = frameId;
    // 沒有 allow-same-origin：iframe 是不透明來源，碰不到這一頁
    frame.setAttribute('sandbox', 'allow-scripts allow-popups');
    frame.setAttribute('referrerpolicy', 'no-referrer');
    frame.srcdoc = buildSrcdoc(debug, frameId);

    frames.set(frameId, frame);
    entry.append(heading, frame);
    list.prepend(entry);

    // 只留最近幾筆，iframe 太多會吃記憶體
    while (list.children.length > MAX_ENTRIES) {
        const last = list.lastElementChild;

        frames.delete(last.querySelector('iframe')?.dataset.frameId);
        last.remove();
    }

    root.classList.remove('is-collapsed');
}

function listen(doc) {
    if (listening) {
        return;
    }

    listening = true;

    const view = doc.defaultView || globalThis.window;

    view?.addEventListener('message', (event) => {
        const message = event.data;

        if (!message || typeof message !== 'object' || typeof message.cgLinkerDump !== 'string') {
            return;
        }

        const frame = frames.get(message.cgLinkerDump);

        // 只認自己開的 iframe；別的視窗送一樣的形狀也不理
        if (!frame || event.source !== frame.contentWindow) {
            return;
        }

        const height = Number(message.height);

        if (Number.isFinite(height) && height > 0) {
            frame.style.height = Math.min(Math.ceil(height), 2000) + 'px';
        }
    });
}
