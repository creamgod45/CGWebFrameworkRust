import CGEvent from '../../cg/Events/Event.js';
import state from '../../cg/state.js';
import { permit } from '../../cg/renderObject.js';
import { renderBlade } from '../../cg/renderBlade.js';

/**
 * 計算機 demo 的事件層。
 *
 * 這支檔案的存在本身就是重點：**邏輯不寫在 HTML 裡**。
 * data-state-* 負責「顯示什麼、記住什麼」，會算東西的部分寫成 CGEvent，
 * 也就是 bundle 內部的程式碼 —— 那裡才 import 得到 state。
 *
 * 分工：
 *   data-state-text   顯示器、記憶值、紙帶      （純宣告，零 JS）
 *   data-state-show   記憶列、紙帶區的顯示與否  （純宣告）
 *   data-state-bind   小數位數下拉             （純宣告，同時餵給下面的邏輯）
 *   calcKey           按鍵運算                  （這裡）
 *   calcServer        送伺服器重算              （這裡，示範明挑 params）
 *
 * 命名空間取自最近的 data-render-blade-object，不是寫死字串 ——
 * 同一頁放兩台計算機，兩份狀態互不相干。
 */

const DIGITS = '0123456789';

/**
 * 這顆按鈕屬於哪一台計算機。
 *
 * 事件是 bundle 內部的程式碼，技術上可以繞過允許清單直接寫狀態 ——
 * 但那樣模板就不再是真相了。這裡照樣過一次 permit()，
 * 沒有 state:write 的物件按了只會在 console 看到拒絕原因。
 */
function store(element) {
    const { ok, name } = permit(element, 'state:write');

    return ok ? state.scope(name) : null;
}

/** 顯示用字串。有指定小數位數就套上去，'auto' 保持原樣 */
function display(value, precision) {
    if (precision === 'auto' || value === '' || Number.isNaN(Number(value))) {
        return value;
    }

    return Number(value).toFixed(Number(precision));
}

/**
 * 把算好的值寫回顯示器。
 *
 * display 是衍生值（entry + precision 算出來的），而綁定層沒有 computed，
 * 所以由這裡負責同步。這是目前宣告式做不到、必須落回 JS 的地方。
 */
function paint(s) {
    s.set('display', display(s.get('entry', '0'), s.get('precision', 'auto')));
}

function apply(a, op, b) {
    switch (op) {
        case '+': return a + b;
        case '-': return a - b;
        case '*': return a * b;
        case '/': return b === 0 ? null : a / b;
        default: return b;
    }
}

/** 紙帶：綁定層沒有清單渲染，所以自己組成一段文字餵給 data-state-text */
function tape(s, line) {
    const lines = s.get('tape', []).concat(line).slice(-8);

    s.set('tape', lines);
    s.set('tapeText', lines.join('\n'));
}

function digit(s, key) {
    const fresh = s.get('fresh', false);
    const entry = fresh ? '' : s.get('entry', '0');

    if (key === '.') {
        s.set('entry', entry.indexOf('.') === -1 ? (entry || '0') + '.' : entry);
    } else {
        s.set('entry', entry === '0' ? key : entry + key);
    }

    s.set('fresh', false);
}

function operator(s, op) {
    const entry = Number(s.get('entry', '0'));
    const acc = s.get('acc', null);
    const pending = s.get('op', null);

    if (acc === null || pending === null) {
        s.set('acc', entry);
    } else {
        const result = apply(acc, pending, entry);

        if (result === null) {
            s.set('error', '除以零');
            return;
        }

        s.set('acc', result);
        s.set('entry', String(result));
    }

    s.set('op', op);
    s.set('fresh', true);
    s.set('error', '');
}

function equals(s) {
    const acc = s.get('acc', null);
    const op = s.get('op', null);
    const entry = Number(s.get('entry', '0'));

    if (acc === null || op === null) {
        return;
    }

    const result = apply(acc, op, entry);

    if (result === null) {
        s.set('error', '除以零');
        return;
    }

    tape(s, acc + ' ' + op + ' ' + entry + ' = ' + result);

    s.set('entry', String(result));
    s.set('acc', null);
    s.set('op', null);
    s.set('fresh', true);
    s.set('error', '');
}

const keys = {
    clear(s) {
        // 小數位數是綁在 <select> 上的，清掉會讓下拉顯示的值與狀態不一致，
        // 所以留著。clear() 只清這台計算機的命名空間，同頁另一台不受影響。
        const precision = s.get('precision', 'auto');

        s.clear();
        s.set('precision', precision);
        s.set('entry', '0');
    },
    back(s) {
        const entry = s.get('entry', '0').slice(0, -1);
        s.set('entry', entry === '' || entry === '-' ? '0' : entry);
    },
    neg(s) {
        const entry = s.get('entry', '0');
        s.set('entry', entry.charAt(0) === '-' ? entry.slice(1) : '-' + entry);
    },
    eq: equals,
    'mem:add'(s) {
        s.set('memory', s.get('memory', 0) + Number(s.get('entry', '0')));
        s.set('hasMemory', true);
    },
    'mem:read'(s) {
        s.set('entry', String(s.get('memory', 0)));
        s.set('fresh', true);
    },
    'mem:clear'(s) {
        s.set('memory', 0);
        s.set('hasMemory', false);
    },
};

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

export const CalcKeyEvent = make('calcKey', function (element) {
    const s = store(element);

    if (!s) {
        return null;
    }

    const key = element.dataset.paramKey || '';

    if (DIGITS.indexOf(key) !== -1 || key === '.') {
        digit(s, key);
    } else if (key.indexOf('op:') === 0) {
        operator(s, key.slice(3));
    } else if (key === 'format') {
        // 小數位數下拉同時掛了 data-state-bind 與這顆事件。
        // CGEvent.bind() 先註冊，所以這裡跑的時候綁定層還沒把新值寫進 state —— 讀
        // 元素本身才拿得到使用者剛選的值。兩層在同一個元素上共存就是這樣處理。
        s.set('precision', element.value);
    } else if (keys[key]) {
        keys[key](s);
    } else {
        console.warn('calcKey：不認得的按鍵 ' + key, element);
        return null;
    }

    paint(s);

    return s.get('display', '0');
});

/**
 * 送伺服器重算。
 *
 * 重點不是「伺服器比較會算」，而是示範分界：狀態不會自己送出去，
 * 要用就自己挑欄位進 params，然後由伺服器重驗（非數字、非法運算子、
 * 除以零都在那邊擋）。片段回來後這台計算機的狀態原封不動 ——
 * 顯示器、記憶值、紙帶都還在。
 */
export const CalcServerEvent = make('calcServer', function (element) {
    const s = store(element);

    if (!s) {
        return null;
    }

    this.lock(element, true);

    return renderBlade({
        name: element.dataset.renderName,
        method: 'components',
        target: element.dataset.renderTarget,
        params: {
            a: String(s.get('acc', s.get('entry', '0'))),
            op: String(s.get('op', '+')),
            b: String(s.get('entry', '0')),
            precision: String(s.get('precision', 'auto')),
        },
        element: element,
    }).finally(() => this.lock(element, false));
});
