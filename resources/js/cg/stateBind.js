import state from './state.js';
import { permit } from './renderObject.js';

/**
 * 把狀態綁到 HTML 上。這是頁面唯一碰得到狀態的入口 —— 沒有 window，
 * 沒有 inline script 管道，只有這幾個屬性，而且要先過允許清單。
 *
 *   <section data-render-blade-object="filters"
 *            data-render-allow="state:read state:write">
 *       <input data-state-bind="keyword">                表單值雙向同步
 *       <span data-state-text="keyword"></span>          顯示文字
 *       <div data-state-show="advanced">…</div>          真值才顯示
 *       <li data-state-class="advanced:is-open">…</li>   真值才加 class
 *       <div data-state-is="step=2">…</div>              值相符才顯示
 *       <li data-state-is-class="step=2:is-current">…</li> 值相符才加 class
 *       <button data-state-set="tab=detail">明細</button> 點了寫入
 *       <button data-state-toggle="advanced">進階</button> 點了反轉布林
 *   </section>
 *
 * 授權：
 *   單向顯示（text / show / class）要 state:read；
 *   會寫入的（bind / set / toggle）要 state:write。
 *   雙向的 data-state-bind 也會讀，但拿得到寫的權限就一定讀得到，不另外要求。
 *
 * 命名空間：key 落在最近那個 data-render-blade-object 的名稱底下，
 * 所以同一個片段渲染在兩個物件裡不會互相蓋。要跨物件共用就加 @：
 * data-state-text="@theme"（一樣要有該物件的 state:read）。
 *
 * 綁定時機與 CGEvent.bind() 一樣：頁面 boot 一次，renderBlade 每次插入內容再一次。
 *
 * 生命週期最麻煩的是「解除訂閱」——片段被換掉後節點沒了，訂閱卻還在，
 * 會對死節點寫字。這裡的作法是每次綁定前先掃一遍註冊表，
 * 把 isConnected === false 的通通退訂。不需要呼叫端配合，也就不會有人忘記。
 */

/** { element, slot, off } —— off() 是 state.subscribe 回傳的解除函式 */
const bindings = new Set();

/**
 * 元素 → 已經綁過的 slot 名稱集合。
 *
 * 同一個元素可以同時有 data-state-text 與 data-state-show，所以不能像
 * CGEvent.bind() 那樣用單一個 data-cg-bound 旗標，要記到「哪一種」為止。
 * 用 WeakMap 而不是 dataset：不弄髒 DOM，元素被回收時這裡也跟著消失。
 */
const claimed = new WeakMap();

/** @returns {boolean} false 代表這個 slot 已經綁過，這次要略過 */
function claim(element, slot) {
    let slots = claimed.get(element);

    if (!slots) {
        slots = new Set();
        claimed.set(element, slots);
    }

    if (slots.has(slot)) {
        return false;
    }

    slots.add(slot);

    return true;
}

function release(element, slot) {
    const slots = claimed.get(element);

    if (slots) {
        slots.delete(slot);
    }
}

function sweep() {
    bindings.forEach((entry) => {
        if (!entry.element.isConnected) {
            entry.off();
            // 一併鬆開 slot：同一個節點被抽走後又插回來時，還綁得回去
            release(entry.element, entry.slot);
            bindings.delete(entry);
        }
    });
}

function track(element, slot, off) {
    bindings.add({ element: element, slot: slot, off: off });
}

/**
 * 解析 key 並檢查授權。
 * 'foo' → 該物件命名空間裡的 foo；'@foo' → 跨物件共用的 foo。
 *
 * @returns {{store: Object, key: string}|null} null 代表被拒絕（已經 warn 過）
 */
function resolve(element, rawKey, action) {
    const { ok, name } = permit(element, action);

    if (!ok) {
        return null;
    }

    return rawKey.charAt(0) === '@'
        ? { store: state, key: rawKey.slice(1) }
        : { store: state.scope(name), key: rawKey };
}

/** data-state-set="tab=detail" 的右半邊：能當 JSON 就當 JSON，不行就是字串 */
function literal(raw) {
    try {
        return JSON.parse(raw);
    } catch (error) {
        return raw;
    }
}

function readField(element) {
    if (element.type === 'checkbox') {
        return element.checked;
    }

    // 一組 radio 綁同一個 key：只有被選中的那顆代表目前的值
    if (element.type === 'radio') {
        return element.checked ? element.value : undefined;
    }

    if (element.multiple && element.selectedOptions) {
        return Array.from(element.selectedOptions).map((option) => option.value);
    }

    if (element.type === 'number' || element.type === 'range') {
        return element.value === '' ? null : Number(element.value);
    }

    return element.value;
}

function writeField(element, value) {
    if (element.type === 'checkbox') {
        element.checked = Boolean(value);
        return;
    }

    if (element.type === 'radio') {
        element.checked = element.value === String(value);
        return;
    }

    if (element.multiple && element.options) {
        const wanted = Array.isArray(value) ? value.map(String) : [];
        Array.from(element.options).forEach((option) => {
            option.selected = wanted.indexOf(option.value) !== -1;
        });
        return;
    }

    // null / undefined 寫進 value 會變成字串 'null'
    element.value = value === null || value === undefined ? '' : value;
}

/** 表單元素雙向：初值以 state 為準（有存過才蓋），之後兩邊互相跟 */
function bindField(element) {
    if (!claim(element, 'bind')) {
        return;
    }

    const bound = resolve(element, element.dataset.stateBind, 'state:write');

    if (!bound) {
        release(element, 'bind');
        return;
    }

    const { store, key } = bound;

    // 一組 radio 只有選中的那顆算數，否則後面的空白 radio 會把前面寫的值清掉
    const seedable = element.type === 'radio'
        ? element.checked
        : (element.type === 'checkbox' || element.value !== '');

    if (store.has(key)) {
        writeField(element, store.get(key));
    } else if (seedable) {
        // HTML 寫死的預設值當成初始狀態，省掉「第一次讀是 undefined」的分支
        store.set(key, readField(element));
    }

    // text 用 input（打字即時），select / checkbox / radio 只有 change
    const eventName = (element.tagName === 'SELECT' || element.type === 'checkbox' || element.type === 'radio')
        ? 'change'
        : 'input';

    const onChange = () => store.set(key, readField(element));
    element.addEventListener(eventName, onChange);

    // 別人改了同一個 key 時跟上，但不要把使用者正在打的字覆蓋掉
    const off = store.subscribe(key, (value) => {
        if (document.activeElement !== element) {
            writeField(element, value);
        }
    });

    track(element, 'bind', () => {
        element.removeEventListener(eventName, onChange);
        off();
    });
}

/**
 * 單向：state → DOM。raw 支援 '!' 前綴反相。
 *
 * slot 是給重複綁定保護用的（同一個元素可以有 text + show + class 三種）。
 * paint 收到的第三個參數是「這個元素原本的樣子」—— key 還沒有值、或值被
 * 刪掉時要退回去的東西。沒有這個，data-state-text 一綁上去就會把模板寫的
 * 初值清成空字串。
 */
function bindOutput(element, slot, raw, paint) {
    if (!claim(element, slot)) {
        return;
    }

    const negate = raw.charAt(0) === '!';
    const bound = resolve(element, negate ? raw.slice(1) : raw, 'state:read');

    if (!bound) {
        release(element, slot);
        return;
    }

    const { store, key } = bound;
    const initial = element.textContent;
    const apply = (value) => paint(
        element,
        value === undefined ? undefined : (negate ? !value : value),
        initial
    );

    apply(store.get(key));

    track(element, slot, store.subscribe(key, apply));
}

/** 點擊寫入。走原生 click，不經過 CGEvent，所以沒有節流鎖 */
function bindAction(element, slot, raw, compute) {
    if (!claim(element, slot)) {
        return;
    }

    const [name, value] = raw.split('=');
    const bound = resolve(element, name.trim(), 'state:write');

    if (!bound) {
        release(element, slot);
        return;
    }

    const { store, key } = bound;

    const onClick = () => store.set(key, compute(store.get(key), value));
    element.addEventListener('click', onClick);

    track(element, slot, () => element.removeEventListener('click', onClick));
}

/* 比較型綁定 ---------------------------------------------------------- */

/**
 * 唯一的運算子表。兩個字元的排前面，否則 "step>=2" 會先被 ">" 切開，
 * 右邊變成 "=2"，literal() 解出來是字串，比較永遠不成立。
 */
const COMPARATORS = ['>=', '<=', '!=', '=', '>', '<'];

/** 2 與 "2" 視為相等：狀態可能來自 data-state-init（數字）或欄位（字串） */
function sameValue(a, b) {
    return a === b || String(a) === String(b);
}

/** 兩邊都是數字就比數字，否則比字串 —— 步驟編號與排序值都吃得下 */
function compareValue(a, b) {
    const left = Number(a);
    const right = Number(b);

    if (Number.isNaN(left) || Number.isNaN(right)) {
        return String(a).localeCompare(String(b));
    }

    return left === right ? 0 : (left < right ? -1 : 1);
}

/**
 * "step>=2" → { rawKey: 'step', test: (value) => boolean }
 *
 * @returns {{rawKey: string, test: function}|null}
 */
function parseComparison(expression, element) {
    const text = String(expression).trim();

    for (const operator of COMPARATORS) {
        const cut = text.indexOf(operator);

        // cut < 1：左邊沒有 key（"=2"）也算格式錯
        if (cut < 1) {
            continue;
        }

        const expected = literal(text.slice(cut + operator.length).trim());

        const test = {
            '=': (value) => sameValue(value, expected),
            '!=': (value) => !sameValue(value, expected),
            '>': (value) => compareValue(value, expected) > 0,
            '>=': (value) => compareValue(value, expected) >= 0,
            '<': (value) => compareValue(value, expected) < 0,
            '<=': (value) => compareValue(value, expected) <= 0,
        }[operator];

        return { rawKey: text.slice(0, cut).trim(), test: test };
    }

    console.warn('data-state-is：需要 "key<運算子>值"，例如 step=2 或 maxStep>=3', element);

    return null;
}

/**
 * 一個元素上的多條比較規則共用一次綁定。
 *
 * 這是 README 裡那個「屬性沒有運算式」缺口的補丁：分頁與精靈都要
 * 「等於某個值才亮」，而 data-state-show 只看真假。沒有這一層的話，
 * 每個步驟都得由伺服器多回一個 atStep1 / atStep2 布林 —— 那是把
 * 純顯示邏輯換成一趟往返。
 *
 * 規則可能指向不同的 key，所以訂閱是一組，任何一個變動就整批重畫。
 *
 * @param {Array<{expression: string}>} rules
 * @param {function(Element, object, boolean)} apply
 */
function bindComparison(element, slot, rules, apply) {
    if (!claim(element, slot)) {
        return;
    }

    const bound = [];

    for (const rule of rules) {
        const parsed = parseComparison(rule.expression, element);

        if (!parsed) {
            continue;
        }

        const target = resolve(element, parsed.rawKey, 'state:read');

        // 被拒絕就整個放棄：只綁一半的規則會畫出對不起來的畫面
        if (!target) {
            release(element, slot);
            return;
        }

        bound.push({ ...rule, test: parsed.test, store: target.store, key: target.key });
    }

    if (bound.length === 0) {
        release(element, slot);
        return;
    }

    const paint = () => bound.forEach(
        (item) => apply(element, item, item.test(item.store.get(item.key)))
    );

    const offs = bound.map((item) => item.store.subscribe(item.key, paint));

    paint();

    track(element, slot, () => offs.forEach((off) => off()));
}

/** "step=1:is-current; maxStep>1:is-done" → 每條規則一個 class */
function classRules(raw, element) {
    return String(raw).split(';').map((part) => part.trim()).filter(Boolean).map((part) => {
        // key 本身可能帶 @ 前綴，class 名不會有冒號，所以取最後一個
        const cut = part.lastIndexOf(':');

        if (cut < 1) {
            console.warn('data-state-is-class：需要 "key<運算子>值:class" 格式', element);

            return null;
        }

        return { expression: part.slice(0, cut), className: part.slice(cut + 1).trim() };
    }).filter(Boolean);
}

const paintText = (element, value, initial) => {
    if (value === undefined) {
        // key 還沒有值（或剛被刪掉）：退回模板寫的內容，不要清成空白
        element.textContent = initial;
        return;
    }

    element.textContent = value === null ? '' : String(value);
};

const paintShow = (element, value) => {
    // undefined 與 false 同樣視為「不顯示」—— 沒設定過就是還沒該出現
    element.hidden = !value;
};

/**
 * data-state-init="display=0 open=false" 或 data-state-init='{"display":0}'
 *
 * 只在 key 還不存在時寫入，所以重新渲染不會蓋掉使用者已經操作過的值。
 * 通常寫在物件容器上，一次把這塊 UI 的初值宣告完。
 *
 * 兩種寫法的差別只有值裡能不能有空白：k=v 以空白分隔，值不能含空白；
 * 需要的話改用 JSON 物件。
 */
function applyInit(element) {
    if (!claim(element, 'init')) {
        return;
    }

    const raw = (element.dataset.stateInit || '').trim();

    if (!raw) {
        return;
    }

    let pairs;

    if (raw.charAt(0) === '{') {
        try {
            pairs = Object.entries(JSON.parse(raw));
        } catch (error) {
            console.warn('data-state-init：JSON 格式錯誤', element, error);
            return;
        }
    } else {
        pairs = raw.split(/[\s,]+/).filter(Boolean).map((pair) => {
            const cut = pair.indexOf('=');
            return cut === -1 ? [pair, true] : [pair.slice(0, cut), literal(pair.slice(cut + 1))];
        });
    }

    pairs.forEach(([key, value]) => {
        if (!key) {
            return;
        }

        const bound = resolve(element, key, 'state:write');

        // 已經有值就不動 —— 這是「初始化」不是「重設」
        if (bound && !bound.store.has(bound.key)) {
            bound.store.set(bound.key, value);
        }
    });
}

/**
 * 掃一段 DOM 並完成綁定。root 可以是 document、一般節點，或 shadow root。
 *
 * @param {Document|Element|ShadowRoot} root
 */
export function bindState(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    sweep();

    // 初值要最先寫進去，後面的顯示型綁定才不會先畫一次空的
    root.querySelectorAll('[data-state-init]').forEach((el) => applyInit(el));

    root.querySelectorAll('[data-state-bind]').forEach((el) => bindField(el));

    root.querySelectorAll('[data-state-text]').forEach(
        (el) => bindOutput(el, 'text', el.dataset.stateText, paintText)
    );

    root.querySelectorAll('[data-state-show]').forEach(
        (el) => bindOutput(el, 'show', el.dataset.stateShow, paintShow)
    );

    // data-state-class="advanced:is-open" —— 最後一個冒號後面是要切換的 class
    // （用 lastIndexOf 是因為 key 本身可能帶前綴，例如 @theme:dark）
    root.querySelectorAll('[data-state-class]').forEach((el) => {
        const raw = el.dataset.stateClass;
        const cut = raw.lastIndexOf(':');

        if (cut < 1) {
            console.warn('data-state-class 需要 "key:class" 格式', el);
            return;
        }

        const className = raw.slice(cut + 1);

        bindOutput(el, 'class', raw.slice(0, cut), (element, value) => {
            element.classList.toggle(className, Boolean(value));
        });
    });

    // data-state-is="step=2" —— 值等於（或大於、小於）某個東西才顯示
    root.querySelectorAll('[data-state-is]').forEach((el) => bindComparison(
        el,
        'is',
        [{ expression: el.dataset.stateIs }],
        (element, rule, matched) => {
            element.hidden = !matched;
        }
    ));

    // data-state-is-class="step=1:is-current; maxStep>1:is-done" —— 分號分隔多條
    root.querySelectorAll('[data-state-is-class]').forEach((el) => bindComparison(
        el,
        'isClass',
        classRules(el.dataset.stateIsClass, el),
        (element, rule, matched) => {
            element.classList.toggle(rule.className, matched);
        }
    ));

    root.querySelectorAll('[data-state-set]').forEach(
        (el) => bindAction(el, 'set', el.dataset.stateSet, (current, value) => literal(value))
    );

    root.querySelectorAll('[data-state-toggle]').forEach(
        (el) => bindAction(el, 'toggle', el.dataset.stateToggle, (current) => !current)
    );
}

export default bindState;
