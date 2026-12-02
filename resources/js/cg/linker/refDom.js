/**
 * dom.repeat 的實作：複製頁面上既有的「參考結構」，用資料填好後貼回去。
 *
 * 為什麼：列表的 HTML 每一列都長一樣，伺服器只要送資料（JSON），
 * 結構由頁面上那一份參考列提供 —— 流量只剩資料本身。
 *
 * 掛勾點（都要寫在 @linker 掛載點裡面）：
 *
 *   <tbody>
 *       <tr class="hidden" data-linker-ref-dom="budget">      ← 參考結構，永遠不顯示
 *           <td>%year%</td>
 *           <td><button data-linker-call="edit" data-linker-args='{"id": %id%}'>編輯</button></td>
 *       </tr>
 *       <tr data-linker-ref-empty="budget"><td>沒有資料</td></tr>   ← 選用：沒資料時顯示
 *   </tbody>
 *   <span data-linker-ref-meta="budget:total"></span>             ← 選用：分頁資訊
 *
 * 伺服器：->call('dom.repeat', ['ref' => 'budget', 'items' => $paginator->toArray()])
 *
 * 佔位符：
 *   %year%                    該列的欄位（a.b 取巢狀）
 *   %lang:budget.index%       window.trans 裡已載入的翻譯；翻譯裡的 :year 會換成該列的欄位，
 *                             用法同 __('budget.index', row)。查不到回 key 本身（方便看出漏翻）。
 *                             群組要先在 layout 的 partials.translations 匯出
 *
 * XSS：**整個流程不經過 HTML 解析器。** 參考結構用 cloneNode 複製，資料只透過
 * textContent / setAttribute 寫進去，所以資料裡的 <script>、"><img onerror> 都只是文字。
 *
 * 佔位符能放在哪裡用**白名單**決定 —— 沒列出來的位置一律不填：
 *
 *   - 文字：只有 TEXT_ELEMENTS 裡的標籤（td、span、button…）的直接文字會被替換；
 *     其他標籤（script、style、textarea、svg…）裡的佔位符換成空字串
 *   - 屬性：只有 ATTRIBUTE_RULES 列出的屬性能放，每一個都有自己的檢查方式
 *     （純文字 / 數字 / class 名稱 / 網址 / JSON）。其他屬性裡有佔位符 → 整個屬性移除
 *   - 網址：只有 <a>/<area> 的 href、媒體標籤的 src；協定只放行 http(s)、mailto、tel 與相對網址
 *   - 要多開屬性：在參考結構上寫 data-linker-ref-allow="data-status aria-busy"，
 *     只接受 data-* / aria-*，而且 data-linker-* / data-render-* 這類會被框架當成指令的永遠不行
 */

/** %field% 或 %lang:group.key%。第 1 組 = 翻譯 key，第 2 組 = 欄位路徑 */
export const PLACEHOLDER = /%(?:lang:([A-Za-z0-9_][A-Za-z0-9_.-]*)|([A-Za-z_][A-Za-z0-9_.]*))%/g;

/** 被引號包住的版本（JSON 屬性用），同樣的兩組 */
const QUOTED = /"%(?:lang:([A-Za-z0-9_][A-Za-z0-9_.-]*)|([A-Za-z_][A-Za-z0-9_.]*))%"/;

/**
 * 可以放佔位符的屬性與它的檢查方式（白名單）。
 *
 *   text    純文字，原樣寫入
 *   number  只接受數字
 *   token   class 名稱：每個字只能是英數與 - _ : / . [ ]
 *   url     協定白名單；tags 限定哪些標籤能用
 *   json    值用 JSON 編碼，結果必須是合法 JSON
 */
const ATTRIBUTE_RULES = {
    title: { type: 'text' },
    alt: { type: 'text' },
    placeholder: { type: 'text' },
    value: { type: 'text' },
    label: { type: 'text' },
    abbr: { type: 'text' },
    datetime: { type: 'text' },
    'aria-label': { type: 'text' },
    'aria-description': { type: 'text' },
    'aria-valuetext': { type: 'text' },
    'aria-valuenow': { type: 'number' },
    'aria-valuemin': { type: 'number' },
    'aria-valuemax': { type: 'number' },
    colspan: { type: 'number' },
    rowspan: { type: 'number' },
    min: { type: 'number' },
    max: { type: 'number' },
    step: { type: 'number' },
    class: { type: 'token' },
    href: { type: 'url', tags: ['A', 'AREA'] },
    src: { type: 'url', tags: ['IMG', 'SOURCE', 'AUDIO', 'VIDEO', 'TRACK'] },
    'data-linker-args': { type: 'json' },
};

/** 直接文字可以放佔位符的標籤（白名單） */
const TEXT_ELEMENTS = new Set([
    'A', 'ABBR', 'ADDRESS', 'ARTICLE', 'ASIDE', 'B', 'BDI', 'BDO', 'BLOCKQUOTE', 'BUTTON', 'CAPTION',
    'CITE', 'CODE', 'DATA', 'DD', 'DEL', 'DETAILS', 'DFN', 'DIV', 'DT', 'EM', 'FIGCAPTION', 'FIGURE',
    'FOOTER', 'H1', 'H2', 'H3', 'H4', 'H5', 'H6', 'HEADER', 'I', 'INS', 'KBD', 'LABEL', 'LEGEND', 'LI',
    'MAIN', 'MARK', 'NAV', 'OPTION', 'OUTPUT', 'P', 'PRE', 'Q', 'S', 'SAMP', 'SECTION', 'SMALL', 'SPAN',
    'STRONG', 'SUB', 'SUMMARY', 'SUP', 'TD', 'TH', 'TIME', 'U', 'VAR',
]);

/** data-linker-ref-allow 可以多開的屬性：只能是 data-* / aria-*，且不能是框架會當成指令的 */
const EXTENSIBLE = /^(?:data|aria)-[a-z0-9-]+$/;
const NEVER_EXTENSIBLE = /^data-(?:linker|render|cg|state|param|turbo)(?:-|$)/;

const SAFE_PROTOCOLS = new Set(['http:', 'https:', 'mailto:', 'tel:']);

const NUMBER = /^-?\d+(?:\.\d+)?$/;
const CLASS_TOKEN = /^[A-Za-z0-9_\-:/.[\]]+$/;

/** 參考結構上 data-linker-ref-allow 宣告的額外屬性（只當純文字） */
export function extraAllowed(ref) {
    const raw = ref?.getAttribute?.('data-linker-ref-allow') || '';
    const names = raw.split(/[\s,]+/).map((name) => name.trim().toLowerCase()).filter(Boolean);

    return new Set(names.filter((name) => {
        const ok = EXTENSIBLE.test(name) && !NEVER_EXTENSIBLE.test(name);

        if (!ok) {
            console.warn('linker dom.repeat：data-linker-ref-allow 不接受 ' + name);
        }

        return ok;
    }));
}

/** a.b.c 取值；路徑不存在回 undefined。只走自有屬性，不碰 __proto__ 之類 */
export function lookup(item, path) {
    let value = item;

    for (const key of path.split('.')) {
        if (value === null || typeof value !== 'object' || !Object.prototype.hasOwnProperty.call(value, key)) {
            return undefined;
        }

        value = value[key];
    }

    return value;
}

/**
 * 翻譯。跟頁面上的 window.__ 同一套規則，但不呼叫它 —— window.__ 是全域函式，
 * 誰都能覆寫；這裡只讀 window.trans 的資料。
 */
export function translate(key, item) {
    const line = lookup(globalThis.trans, key);

    if (typeof line !== 'string') {
        return key;
    }

    // 長的名字先換，:idx 才不會被 :id 吃掉一半（Laravel 也是這樣排）
    const names = item && typeof item === 'object'
        ? Object.keys(item).filter((name) => ['string', 'number', 'boolean'].includes(typeof item[name])).sort((a, b) => b.length - a.length)
        : [];

    return names.reduce((carry, name) => carry.replaceAll(':' + name, scalar(item[name])), line);
}

/** 一個佔位符的原始值：翻譯一定是字串，欄位照原樣（JSON 屬性要知道型別） */
function resolve(item, langKey, path) {
    return langKey !== undefined ? translate(langKey, item) : lookup(item, path);
}

/** 純量轉文字；null / undefined / 物件 → 空字串（物件不該被印成 [object Object]） */
export function scalar(value) {
    if (value === null || value === undefined) {
        return '';
    }

    if (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean' || typeof value === 'bigint') {
        return String(value);
    }

    return '';
}

export function hasPlaceholder(text) {
    PLACEHOLDER.lastIndex = 0;

    return typeof text === 'string' && PLACEHOLDER.test(text);
}

/** 文字節點：直接換成純文字 */
export function fillText(text, item) {
    return text.replace(PLACEHOLDER, (_, langKey, path) => scalar(resolve(item, langKey, path)));
}

/**
 * 網址是否安全。相對網址（/x、x、#x、?x）一律放行；有協定的只放行白名單。
 * 用 URL 解析而不是比字串開頭 —— "java\tscript:"、" JavaScript:" 這種變形都會被正規化。
 */
export function safeUrl(value, base = 'https://example.invalid/') {
    const text = String(value).trim();

    if (text === '') {
        return true;
    }

    let parsed;

    try {
        parsed = new URL(text, base);
    } catch {
        return false;
    }

    // 沒寫協定的相對網址會繼承 base 的 https:
    return SAFE_PROTOCOLS.has(parsed.protocol);
}

/**
 * JSON 屬性的替換。被引號包住的 "%x%" → 字串內容的跳脫；裸的 %x% → JSON 值。
 * 結果不是合法 JSON 回 null。
 */
export function fillJson(text, item) {
    // 一次掃完：分兩次的話，第一次填進去的資料如果剛好長得像 %x% 會被第二次再換一遍
    const both = new RegExp(QUOTED.source + '|' + PLACEHOLDER.source, 'g');

    const out = text.replace(both, (_, qLang, qPath, langKey, path) => {
        if (qLang !== undefined || qPath !== undefined) {
            return JSON.stringify(scalar(resolve(item, qLang, qPath)));
        }

        // 數字、布林、null、字串、陣列、物件都用 JSON 編碼，資料逃不出它那一格
        return JSON.stringify(resolve(item, langKey, path)) ?? 'null';
    });

    try {
        JSON.parse(out);
    } catch {
        return null;
    }

    return out;
}

function fillUrl(text, item) {
    const whole = text.trim().match(new RegExp('^' + PLACEHOLDER.source + '$'));

    // 整格是佔位符：值原樣放進去，再檢查協定
    // 嵌在網址中間（/budget/%id%/edit）：當成一段路徑或參數值編碼
    const value = whole
        ? scalar(resolve(item, whole[1], whole[2]))
        : text.replace(PLACEHOLDER, (_, langKey, path) => encodeURIComponent(scalar(resolve(item, langKey, path))));

    return safeUrl(value) ? value : null;
}

/**
 * 一個屬性的替換結果。回 null = 這個屬性要移除。
 *
 * 白名單：不在 ATTRIBUTE_RULES、也不在 extra 裡的屬性只要有佔位符就移除。
 * 沒有佔位符的屬性是模板作者寫的，原樣保留。
 *
 * @param {string} name 小寫屬性名
 * @param {string} tagName 大寫標籤名（網址屬性要看標籤）
 * @param {Set<string>} extra data-linker-ref-allow 多開的屬性
 */
export function fillAttribute(name, text, item, tagName = '', extra = new Set()) {
    if (!hasPlaceholder(text)) {
        return text;
    }

    const rule = Object.prototype.hasOwnProperty.call(ATTRIBUTE_RULES, name)
        ? ATTRIBUTE_RULES[name]
        : (extra.has(name) ? { type: 'text' } : null);

    if (!rule) {
        return null;
    }

    if (rule.tags && !rule.tags.includes(String(tagName).toUpperCase())) {
        return null;
    }

    switch (rule.type) {
        case 'text':
            return fillText(text, item);

        case 'number': {
            const value = fillText(text, item).trim();

            return NUMBER.test(value) ? value : null;
        }

        case 'token': {
            const value = fillText(text, item).trim();
            const tokens = value.split(/\s+/).filter(Boolean);

            return tokens.every((token) => CLASS_TOKEN.test(token)) ? tokens.join(' ') : null;
        }

        case 'url':
            return fillUrl(text, item);

        case 'json':
            return fillJson(text, item);

        default:
            return null;
    }
}

/** 文字節點：父元素在白名單才替換，否則佔位符換成空字串 */
export function fillTextNode(text, item, parentTag) {
    if (TEXT_ELEMENTS.has(String(parentTag).toUpperCase())) {
        return fillText(text, item);
    }

    console.warn('linker dom.repeat：<' + String(parentTag).toLowerCase() + '> 裡不能放佔位符，已清空');

    return text.replace(PLACEHOLDER, '');
}

/** 參考結構的複製本：拿掉參考標記與隱藏，替換佔位符 */
export function cloneRef(ref, item, name, extra = extraAllowed(ref)) {
    const node = ref.cloneNode(true);

    node.removeAttribute('data-linker-ref-dom');
    node.removeAttribute('data-linker-ref-allow');
    node.removeAttribute('hidden');
    node.classList?.remove('hidden');
    node.setAttribute('data-linker-ref-clone', name);

    fillTree(node, item, extra);

    return node;
}

function fillTree(root, item, extra) {
    const stack = [root];

    while (stack.length) {
        const node = stack.pop();

        if (node.nodeType === 3) {
            if (hasPlaceholder(node.nodeValue)) {
                node.nodeValue = fillTextNode(node.nodeValue, item, node.parentNode?.tagName || '');
            }

            continue;
        }

        if (node.nodeType !== 1) {
            continue;
        }

        // 先複製一份名單：迴圈裡會移除屬性
        Array.from(node.attributes).forEach((attribute) => {
            const name = attribute.name.toLowerCase();
            const filled = fillAttribute(name, attribute.value, item, node.tagName, extra);

            if (filled === null) {
                console.warn('linker dom.repeat：屬性 ' + name + ' 不在白名單或值不合格，已移除', node);
                node.removeAttribute(attribute.name);
            } else if (filled !== attribute.value) {
                node.setAttribute(attribute.name, filled);
            }
        });

        stack.push(...node.childNodes);
    }
}

/** items 可以直接是陣列，也可以是 Laravel paginator 的 toArray()（取 data） */
export function rowsOf(items) {
    if (Array.isArray(items)) {
        return items;
    }

    if (items && typeof items === 'object' && Array.isArray(items.data)) {
        return items.data;
    }

    return [];
}

function cssName(name) {
    return String(name).replace(/["\\]/g, '\\$&');
}

/**
 * 執行 dom.repeat。
 *
 * @param {{ref?: string, items: Array|Object, mode?: string}} args
 * @param {ParentNode} root 掛載點（選擇器限制在它裡面）
 * @returns {Element[]} 貼上去的節點
 */
export function repeat(args, root) {
    const name = typeof args.ref === 'string' && args.ref !== '' ? args.ref : '';
    const refSelector = name ? '[data-linker-ref-dom="' + cssName(name) + '"]' : '[data-linker-ref-dom]';
    const ref = root.querySelector(refSelector);

    if (!ref || !ref.parentNode) {
        console.warn('linker dom.repeat：找不到參考結構 ' + refSelector);

        return [];
    }

    const label = name || ref.getAttribute('data-linker-ref-dom') || 'ref';
    const extra = extraAllowed(ref);
    const parent = ref.parentNode;
    const mode = args.mode === 'append' || args.mode === 'prepend' ? args.mode : 'replace';
    const rows = rowsOf(args.items);

    // replace：清掉參考結構與空狀態以外的所有東西（包含伺服器第一次渲染的列）
    if (mode === 'replace') {
        Array.from(parent.childNodes).forEach((child) => {
            if (child === ref || (child.nodeType === 1 && child.hasAttribute('data-linker-ref-empty'))) {
                return;
            }

            child.remove();
        });
    }

    const clones = rows
        .filter((row) => row && typeof row === 'object')
        .map((row) => cloneRef(ref, row, label, extra));

    if (mode === 'prepend') {
        // 插在參考結構後面 = 其他列的最前面
        ref.after(...clones);
    } else {
        parent.append(...clones);
    }

    const total = parent.querySelectorAll(':scope > [data-linker-ref-clone]').length;

    root.querySelectorAll('[data-linker-ref-empty]').forEach((node) => {
        const owner = node.getAttribute('data-linker-ref-empty');

        if (!owner || owner === label) {
            node.hidden = total > 0;
        }
    });

    fillMeta(root, label, args.items);

    return clones;
}

/** <span data-linker-ref-meta="budget:total"> ← paginator 的 total */
function fillMeta(root, label, items) {
    if (!items || typeof items !== 'object' || Array.isArray(items)) {
        return;
    }

    root.querySelectorAll('[data-linker-ref-meta]').forEach((node) => {
        const spec = node.getAttribute('data-linker-ref-meta') || '';
        const [owner, key] = spec.includes(':') ? spec.split(':', 2) : [label, spec];

        if (owner === label && key && key !== 'data') {
            node.textContent = scalar(lookup(items, key));
        }
    });
}

/**
 * 第一次載入：伺服器把第一頁資料嵌在頁面裡，不用等一次 linker 往返。
 *
 *   @linkerRefSeed('budget', $items)
 *   → <script type="application/json" data-linker-ref-seed="budget">{...}</script>
 *
 * 跟 dom.repeat 走同一條路（同一份參考結構、同一套 XSS 處理）。
 * linker.js 在綁定事件**之前**呼叫，所以複製出來的按鈕會一起被綁到。
 *
 * @returns {Element[]} 貼上去的節點
 */
export function applySeeds(root) {
    if (!root || typeof root.querySelectorAll !== 'function') {
        return [];
    }

    const seeds = Array.from(root.querySelectorAll('[data-linker-ref-seed]'));

    if (typeof root.hasAttribute === 'function' && root.hasAttribute('data-linker-ref-seed')) {
        seeds.unshift(root);
    }

    return seeds.flatMap((seed) => {
        // 只認 JSON 資料區塊；同一份種子只套一次（片段重新掃描時不重複貼）
        if (seed.tagName !== 'SCRIPT' || seed.getAttribute('type') !== 'application/json' || seed.hasAttribute('data-linker-ref-seeded')) {
            return [];
        }

        seed.setAttribute('data-linker-ref-seeded', '');

        let items;

        try {
            items = JSON.parse(seed.textContent || 'null');
        } catch (error) {
            console.warn('linker ref seed：JSON 格式錯誤', seed, error);

            return [];
        }

        const host = seed.closest?.('[data-linker]') || root;

        return repeat({ ref: seed.getAttribute('data-linker-ref-seed'), items }, host);
    });
}
