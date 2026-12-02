import { endpoint } from './endpoints.js';
import state from './state.js';
import { permit } from './renderObject.js';
import { report, isDebug } from './debug.js';
import { presentDumps } from './linker/dumps.js';
import { applySeeds } from './linker/refDom.js';
import { run as runAction, has as hasAction } from './linker/actions.js';
import {
    applyTransportCursor,
    createHostQueue,
    requestLinker,
    runPipeline as runTransportPipeline,
    withBusy,
} from './linker/transport.js';
import { createPacer, minDelayOf } from './linker/pace.js';
import { createConnectivity } from './linker/connectivity.js';

/**
 * $linker —— DOM 與伺服器 LinkerComponent 之間的橋。
 *
 * 模型是 RPC：前端送「呼叫哪一支業務方法、參數是什麼」，伺服器回
 *   data     —— 寫進客戶端狀態存放區，由既有的 data-state-* 自己上畫
 *   pipeline —— 具名動作序列，查表執行
 *
 * **沒有 eval。** 伺服器送的是資料不是程式，能力上限等於
 * resources/js/linker/actions.js 註冊了什麼 —— 那份清單就是
 * 「伺服器最多能叫瀏覽器做什麼」的完整答案。
 *
 * 這一支不含任何業務邏輯，也不會因為新增模組而長大。模組要做的事
 * 全部在 PHP 的 #[Computable] 方法裡。
 *
 * 宣告式屬性：
 *   <div @linker('customer')>                    掛載點（伺服器產生 instance）
 *   <button data-linker-call="edit"              呼叫哪一支方法
 *           data-linker-args='{"id": 3}'>        參數：JSON、欄位名清單、或 "form"
 *   <select data-linker-args='{"id": 3}'
 *           data-linker-value="user">            把自己的值併進參數的哪個 key
 *   <button data-linker-args="body,internal"
 *           data-linker-extra='{"id": 12}'>      固定值，最後併上去
 *   <input  data-linker-call="search"
 *           data-linker-on="input"               預設 click；表單元素預設 change
 *           data-linker-debounce="400"           節流，避免每個鍵一次請求
 *           data-linker-args="keyword"           從狀態或欄位取值
 *           data-linker-confirm="確定刪除？"        送出前二次確認（notify callout）
 *           data-linker-confirm-danger              破壞性：danger 樣式且要按兩次
 *           data-linker-confirm-title="刪除"        callout 標題
 *           data-linker-confirm-label="刪除"        確認鈕文字
 *           data-linker-confirm-target="#host">     插在哪個容器（預設右下角堆疊）
 *
 * 一個元素要掛多組觸發（例如「打字時預查、離開欄位才送出」）用 @linkerBind，
 * 產出的是一個 JSON 陣列，每組各自有方法、參數、節流、確認：
 *
 *   <input data-linker-bind='[
 *       {"on":"input","call":"preview","debounce":300,"args":"keyword"},
 *       {"on":"blur","call":"commit","args":"form"}
 *   ]'>
 *
 * 三條規則讓多組綁定不會互相打架：
 *   1. 同一個元素上的新觸發，會清掉這個元素還在等的 debounce
 *      —— blur 的 commit 會取消還沒送出的 preview
 *   2. timer 是 per-binding 的，不同元素、不同綁定互不干擾
 *   3. prevent 預設只對 click 與 submit 為真，其餘事件不擋預設行為
 *
 * 最低送出間隔：掛載點的 data-linker-min-delay（毫秒，來自
 * config('linker.interaction.min_delay_seconds'，原廠 0.8 秒)）。掛載後按鈕先
 * disabled、滿間隔才 enable；每次送出後要「回應回來」且「滿間隔」才再開放，
 * 期間的按鈕觸發直接丟棄，欄位則只留最後一次、時間到再送。規則在
 * resources/js/linker/pace.js。debounce 先算，間隔管的是真正送出那一刻。
 *
 * **純前端的預處理不要走這裡。** 格式化、算字數、顯示預覽是 data-state-*
 * 的工作；第二組綁定留給真的需要伺服器的預查（查重、算金額、算運費）。
 */

/** 每個實際掛載節點一條佇列；同 alias、脫離 DOM 的節點也不會互相碰撞。 */
const enqueue = createHostQueue((error, context) => {
    report(error, { scope: 'linker.queue', request: context.host });
});
const runtimes = new WeakMap();
const pacer = createPacer();
const connectivity = createConnectivity();

/**
 * 給使用者看的固定文字：從語系檔（window.trans 的 linker 群組）拿，
 * 漏載時用後備文字。**不用 payload.message** —— 失敗訊息不該帶伺服器內容出來。
 */
function fixedMessage(key, fallback) {
    const text = typeof window.__ === 'function' ? window.__('linker.' + key) : '';

    return typeof text === 'string' && text !== '' && text !== 'linker.' + key ? text : fallback;
}

function meta(name) {
    const el = document.querySelector('meta[name="' + name + '"]');
    return el ? el.getAttribute('content') : '';
}

/** 往上找最近的 [data-linker] 掛載點，跨 shadow root */
function hostOf(element) {
    let node = element;

    while (node) {
        if (node.nodeType === Node.ELEMENT_NODE) {
            const found = node.closest('[data-linker]');

            if (found) {
                return found;
            }

            node = node.getRootNode();
            continue;
        }

        node = node.host || null;
    }

    return null;
}

/**
 * 收集參數。三種寫法：
 *   data-linker-args='{"id": 3}'   固定值（JSON）
 *   data-linker-args="form"        最近的 form 全部欄位
 *   data-linker-args="keyword,tab" 具名：先找同名欄位，再找狀態
 *
 * 規格（args / extra / value）來自 binding 而不是 dataset —— 一個元素可以有
 * 多組綁定，各自帶各自的參數。值還是每次觸發才讀，規格則是綁定時就定了。
 */
function argsOf(element, binding, scopeName) {
    const raw = (binding.args || '').trim();

    if (!raw) {
        return withExtra(element, binding, withOwnValue(element, binding, {}));
    }

    if (raw.charAt(0) === '{') {
        try {
            return withExtra(element, binding, withOwnValue(element, binding, JSON.parse(raw)));
        } catch (error) {
            console.warn('linker：data-linker-args JSON 格式錯誤', element, error);
            return {};
        }
    }

    if (raw === 'form') {
        const form = element.closest('form');

        if (!form) {
            console.warn('linker：data-linker-args="form" 但找不到 form', element);
            return {};
        }

        /*
         * 讓已註冊的 submit guard 有機會擋下（FileDrop 在上傳中 / 失敗時會擋）。
         * 對 form 派事件不會真的送出，只是讓 handler 有機會 preventDefault()。
         * 這一段是從 CGEvent.guardSubmit() 搬過來的 —— 換了通訊層，
         * 但「上傳沒完成就不准送」這條規則不該重寫一次。
         */
        if (!form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }))) {
            return null;
        }

        const out = {};

        new FormData(form).forEach((value, key) => {
            // 檔案位元組不進 JSON —— 上傳走 FileDrop 自己的端點，見架構書。
            // 這裡進來的是 FileDrop 完成後寫下的 file id（純量）
            if (value instanceof File || key === '_token') {
                return;
            }

            /*
             * name[] 要收成陣列。
             *
             * FileDrop 多檔模式會產生一組 <input name="files[]">，每個檔案一個。
             * 直接 out[key] = value 的話：key 會是 "files[]"（伺服器要的是
             * "files"），而且後面的值會蓋掉前面的，五個附件只剩一個。
             * 重複的同名欄位（checkbox 群組）也走同一條路。
             */
            const many = key.endsWith('[]');
            const name = many ? key.slice(0, -2) : key;

            if (! many && ! Object.prototype.hasOwnProperty.call(out, name)) {
                out[name] = value;

                return;
            }

            const current = out[name];

            if (Array.isArray(current)) {
                current.push(value);
            } else {
                out[name] = current === undefined ? [value] : [current, value];
            }
        });

        return out;
    }

    const out = {};

    raw.split(/[\s,]+/).filter(Boolean).forEach((key) => {
        const field = element.form?.elements?.[key] ?? document.querySelector('[name="' + key + '"]');

        if (element.dataset.stateBind === key) {
            // 綁定層與這支掛在同一個元素上時，元素本身才是最新的值
            out[key] = element.type === 'checkbox' ? element.checked : element.value;
        } else if (field) {
            out[key] = field.type === 'checkbox' ? field.checked : field.value;
        } else if (scopeName) {
            out[key] = state.scope(scopeName).get(key, null);
        }
    });

    return withExtra(element, binding, out);
}

/**
 * data-linker-extra='{"id": 5}'：固定值，最後併上去。
 *
 * 給「幾個欄位 + 一個伺服器已知的 id」這種組合用：
 *   data-linker-args="body,internal" data-linker-extra='{"id": 12}'
 *
 * 放最後是刻意的 —— 固定值不該被同名欄位蓋掉。
 */
function withExtra(element, binding, args) {
    const raw = (binding.extra || '').trim();

    if (!raw) {
        return args;
    }

    try {
        return { ...args, ...JSON.parse(raw) };
    } catch (error) {
        console.warn('linker：data-linker-extra JSON 格式錯誤', element, error);

        return args;
    }
}

/**
 * data-linker-value="user"：把**這個元素自己的值**併進參數。
 *
 * 給「固定 id + 自己的值」這種組合用，例如表格裡的指派下拉：
 *   data-linker-args='{"id": 5}' data-linker-value="user"
 *
 * 少了這個的話，JSON 形式的參數是死的 —— 下拉選了誰伺服器完全不知道。
 * 這是實測撞出來的：assign() 收到的 args 只有 id，讀 user 就是 undefined。
 */
function withOwnValue(element, binding, args) {
    const key = binding.value;

    if (!key) {
        return args;
    }

    return {
        ...args,
        [key]: element.type === 'checkbox' ? element.checked : element.value,
    };
}

/**
 * 統一的失敗處理。這一段是整套設計省下最多程式碼的地方 ——
 * 每個模組不再各寫一次「這次失敗是哪一種、要畫在哪」。
 */
function handleFailure(payload, element) {
    const form = element.closest('form');

    switch (payload.kind) {
        case 'validation':
            paintFieldErrors(form, payload.errors || {});
            break;

        case 'policy':
        case 'service':
            runAction('ui.toast', { level: 'error', message: payload.message || '' }, { element });
            break;

        case 'expired':
            // 實例過期是正常流程：重載這一塊，伺服器會發新的 instance
            runAction('ui.toast', { level: 'warning', message: payload.message || '' }, { element });
            break;

        case 'conflict':
            runAction('ui.toast', { level: 'warning', message: payload.message || '' }, { element });
            break;

        case 'debug':
            // dd() 中斷：內容已經在 dump 面板，這裡只提醒，不當成錯誤回報
            runAction('ui.toast', { level: 'warning', message: payload.message || 'dd()' }, { element });
            break;

        case 'network':
            // 使用者那一端的狀態，不是 bug：不送進 report()/cg:error，也不自動重送。
            // 畫面（含欄位裡打到一半的字）原封不動 —— 失敗不跑 then，form.reset 不會發生
            runAction('ui.toast', {
                level: 'warning',
                message: fixedMessage(payload.reason === 'unavailable' ? 'unavailable' : 'network', payload.message || ''),
            }, { element });

            if (isDebug()) {
                console.warn('[linker] network', payload.reason, payload.status ?? '');
            }
            break;

        default: {
            // 使用者看到的是固定的一句話；細節（伺服器例外、stack）只在 debug 的 console
            runAction('ui.toast', { level: 'error', message: fixedMessage('fatal', '系統發生錯誤，已記錄。') }, { element });

            if (payload.reported) {
                break;
            }

            const error = new Error(payload.message || 'linker fatal');

            if (payload.server) {
                error.server = payload.server;
            }

            report(error, { scope: 'linker', element: element });
        }
    }
}

function paintFieldErrors(form, errors) {
    if (!form) {
        return;
    }

    form.querySelectorAll('[data-linker-error]').forEach((node) => node.remove());
    form.querySelectorAll('[aria-invalid="true"]').forEach((node) => node.removeAttribute('aria-invalid'));

    Object.keys(errors).forEach((field) => {
        const input = form.querySelector('[name="' + field + '"]');
        const message = Array.isArray(errors[field]) ? errors[field][0] : errors[field];

        if (!input) {
            return;
        }

        input.setAttribute('aria-invalid', 'true');

        const hint = document.createElement('span');
        hint.className = 'form-input-error';
        hint.setAttribute('data-linker-error', field);
        // textContent：訊息來自伺服器，但一律當資料處理
        hint.textContent = message;
        input.insertAdjacentElement('afterend', hint);
    });
}

/**
 * 依序執行 pipeline。stop-on-error，失敗跳到最近的 catch。
 *
 * @param {boolean} failed 起始狀態。整通呼叫就失敗時傳 true —— 那時 then
 *                         全部略過，只有 catch / always 會跑
 */
async function runPipeline(pipeline, context, failed = false) {
    return runTransportPipeline(pipeline, context, failed, {
        hasAction,
        runAction,
        reportError: (error, details) => report(error, {
            scope: 'linker.pipeline',
            request: details.request,
        }),
        warn: (...args) => console.warn(...args),
    });
}

/**
 * 送一次呼叫。同一個掛載節點會排隊，避免 rev 對不上或回應互蓋。
 */
function call(host, method, args, element, scopeName, runtime = {}) {
    return enqueue(host, () => executeCall(host, method, args, element, scopeName, runtime));
}

async function executeCall(host, method, args, element, scopeName, runtime) {
    return withBusy(host, element, async () => {
        const payload = await receive(host, method, args, element, runtime);

        return applyResponse(host, payload, element, scopeName, runtime);
    });
}

async function receive(host, method, args, element, runtime) {
    const payload = await requestLinker(host, method, args, {
        endpoint: endpoint('linker'),
        csrfToken: meta('csrf-token'),
        fetchImpl: runtime.fetchImpl,
        reportError: (error, context) => report(error, {
            scope: 'linker.transport',
            element,
            request: context.request,
        }),
    });

    applyTransportCursor(host, payload);
    connectivity.observe(payload);

    // 伺服器端的 dump()/dd()。presentDumps 自己吞掉所有錯誤，不會中斷這次呼叫
    presentDumps(payload, { alias: host.dataset.linker || '', method }, { debugEnabled: isDebug() });

    return payload;
}

async function applyResponse(host, payload, element, scopeName, runtime) {
    const context = {
        element,
        host,

        /**
         * Pipeline 專用 reentrant 呼叫。已持有 host queue，所以直接 inline；
         * 一般事件與匯出的 callLinker() 仍必須排隊，不能繞過回應順序。
         */
        callLinker(method, args = {}, nestedElement = null) {
            const target = nestedElement || element;

            if (nestedElement && hostOf(nestedElement) !== host) {
                return Promise.reject(new Error('Nested Linker call must use the current host.'));
            }

            const nestedScope = target === element ? scopeName : grantOf(target);

            return executeCall(host, method, args, target, nestedScope, runtime);
        },
    };

    if (!payload.ok) {
        handleFailure(payload, element);

        /*
         * 失敗也要跑 pipeline。
         *
         * 起始狀態是「已失敗」，所以 then 全部略過，只有伺服器明寫的
         * catch / always 會執行。少了這一行，LinkerResponse::catch()
         * 是**永遠跑不到的死程式碼** —— 而它正是「驗證沒過，把使用者
         * 送回出問題的那一步」唯一的表達方式（單次送出的精靈會用到）。
         */
        await runPipeline(payload.pipeline, context, true);

        return payload;
    }

    // 先寫狀態再跑 pipeline：順序反過來的話，dom.scrollTo 會看到還沒更新的畫面。
    // scopeName 是綁定時就決定好的，所以這裡不受「元素已經被換掉」影響
    if (scopeName) {
        Object.entries(payload.data || {}).forEach(
            ([key, value]) => state.scope(scopeName).set(key, value)
        );
    }

    await runPipeline(payload.pipeline, context);

    return payload;
}

/**
 * 命名空間在**綁定當下**解析，不是等回應回來才問。
 *
 * 這是實測撞出來的：permit() 靠 closest() 往上找物件，而回應回來的時候
 * 元素常常已經不在 DOM 上了 —— 佇列裡的第二個呼叫尤其明顯，前一個
 * pipeline 的 render.fragment 剛把它的容器換掉。對脫離的節點呼叫
 * closest() 一定找不到祖先，於是每次呼叫都噴一行「不在任何物件裡面」。
 *
 * 授權本來就該在綁定時決定：那時元素還在樹上，模板也還是真相。
 */
function grantOf(element) {
    const { ok, name } = permit(element, 'state:write');

    return ok ? name : null;
}

/* 綁定規格 ------------------------------------------------------------ */

/**
 * 只有這兩種事件預設會擋掉瀏覽器的預設行為。
 *
 * submit 在列表裡是刻意的：綁在 form 的 submit 上而不擋，會變成
 * linker 呼叫送出去、瀏覽器同時原生送出跳頁 —— 送兩次。
 * 要走漸進增強（沒有 JS 時用原生送出）就明寫 prevent: false。
 */
const PREVENT_BY_DEFAULT = ['click', 'submit'];

/**
 * 一個元素身上的綁定清單。
 *
 * 兩種來源，新的優先：
 *   data-linker-bind='[{...},{...}]'   多組（@linkerBind 產生）
 *   data-linker-call="…" + 其餘純量屬性  單組（舊語法，繼續支援）
 *
 * 舊語法的 data-linker-on 收逗號分隔的多個事件，展開成多組相同的綁定
 * —— 「同一支方法、多個時機」不值得為它寫一個 JSON 陣列。
 */
function bindingsOf(element) {
    const raw = (element.dataset.linkerBind || '').trim();

    if (raw) {
        let list;

        try {
            list = JSON.parse(raw);
        } catch (error) {
            console.warn('linker：data-linker-bind JSON 格式錯誤', element, error);

            return [];
        }

        if (!Array.isArray(list)) {
            console.warn('linker：data-linker-bind 要是陣列', element);

            return [];
        }

        return list.map((item) => normalizeBinding(item, element)).filter(Boolean);
    }

    if (!element.dataset.linkerCall) {
        return [];
    }

    const base = {
        call: element.dataset.linkerCall,
        args: element.dataset.linkerArgs,
        value: element.dataset.linkerValue,
        extra: element.dataset.linkerExtra,
        debounce: element.dataset.linkerDebounce,
        confirm: {
            message: element.dataset.linkerConfirm || '',
            title: element.dataset.linkerConfirmTitle || '',
            label: element.dataset.linkerConfirmLabel || '',
            target: element.dataset.linkerConfirmTarget || '',
            // 有這個屬性就走 abort（danger + 要按兩次）
            danger: element.hasAttribute('data-linker-confirm-danger'),
        },
    };

    const events = (element.dataset.linkerOn || '').split(/[\s,]+/).filter(Boolean);

    if (events.length === 0) {
        return [normalizeBinding(base, element)].filter(Boolean);
    }

    return events
        .map((on) => normalizeBinding({ ...base, on: on }, element))
        .filter(Boolean);
}

/**
 * 把一組綁定整成固定形狀。
 *
 * args / extra 一律收斂成字串，讓 argsOf() 只有一條程式碼路徑：
 * JSON 寫成物件、具名寫成陣列都可以，這裡轉回它認得的形式。
 */
function normalizeBinding(item, element) {
    if (!item || typeof item !== 'object' || !item.call) {
        console.warn('linker：綁定缺少 call', element, item);

        return null;
    }

    const isField = ['INPUT', 'SELECT', 'TEXTAREA'].includes(element.tagName);
    const on = item.on || (isField ? 'change' : 'click');
    const confirm = typeof item.confirm === 'string' ? { message: item.confirm } : (item.confirm || {});

    return {
        call: String(item.call),
        on: on,
        // slot 同時是防重綁的鍵：同一個元素上「同事件同方法」只綁一次
        slot: on + '·' + item.call,
        args: stringifySpec(item.args),
        value: item.value ? String(item.value) : '',
        extra: stringifySpec(item.extra),
        debounce: Number(item.debounce || 0),
        prevent: typeof item.prevent === 'boolean' ? item.prevent : PREVENT_BY_DEFAULT.includes(on),
        confirm: {
            message: confirm.message || '',
            title: confirm.title || '',
            label: confirm.label || '',
            target: confirm.target || '',
            destructive: Boolean(confirm.danger || confirm.destructive),
        },
    };
}

function stringifySpec(value) {
    if (value === undefined || value === null || value === '') {
        return '';
    }

    if (typeof value === 'string') {
        return value;
    }

    // 陣列 = 具名清單，物件 = JSON 字面值
    return Array.isArray(value) ? value.join(',') : JSON.stringify(value);
}

/* 綁定 --------------------------------------------------------------- */

/** 元素 → 已經綁過的 slot。用 WeakMap 而不是旗標：一個元素可以有多組綁定 */
const claimed = new WeakMap();

/**
 * 元素 → 還在等的 debounce timer。
 *
 * 掛在元素上而不是全域 Map 是必要的：舊版的 key 是「方法名 + 欄位 name」，
 * 兩顆都沒有 name、又呼叫同一支方法的按鈕會互相取消。
 */
const pending = new WeakMap();

/**
 * 同一個元素上的新觸發，清掉這個元素還在等的所有 debounce。
 *
 * 這條規則就是多組綁定的競態答案：input 的預查還在等 300ms，blur 的
 * commit 進來時預查就該作廢 —— 送出去只會多一次往返，而且回應順序
 * 還可能讓舊的欄位錯誤蓋掉新的。要保留就把 debounce 拿掉自己排。
 */
function cancelPending(element) {
    const timers = pending.get(element);

    if (!timers) {
        return;
    }

    timers.forEach((id) => clearTimeout(id));
    timers.clear();
}

/**
 * @param {{fetchImpl?: typeof fetch}} runtime 測試可注入 fetch；正式環境使用瀏覽器 fetch。
 */
export function bindLinker(root, runtime = {}) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    root.querySelectorAll('[data-linker-call], [data-linker-bind]').forEach((element) => {
        // 參考結構只是被複製的範本（%id% 還沒填），本身不能被點
        if (element.closest?.('[data-linker-ref-dom]')) {
            return;
        }

        const bindings = bindingsOf(element);

        if (bindings.length === 0) {
            return;
        }

        const host = hostOf(element);

        if (!host) {
            console.warn('linker：這個元素不在任何 @linker 掛載點裡面', element);

            return;
        }

        runtimes.set(host, runtime);

        const minDelay = minDelayOf(host);

        // 掛載後先等一段時間才開放互動
        pacer.arm(element, minDelay);

        // 綁定當下就決定命名空間與授權，同一個元素的每組綁定共用
        const scopeName = grantOf(element);

        let slots = claimed.get(element);

        if (!slots) {
            slots = new Set();
            claimed.set(element, slots);
        }

        bindings.forEach((binding) => {
            if (slots.has(binding.slot)) {
                return;
            }

            slots.add(binding.slot);

            element.addEventListener(binding.on, (event) => {
                if (binding.prevent) {
                    event.preventDefault();
                }

                cancelPending(element);

                const fire = () => {
                    const args = argsOf(element, binding, scopeName);

                    // null 代表被 guard 擋下（例如 FileDrop 還在上傳）
                    if (args === null) {
                        return Promise.resolve(null);
                    }

                    return call(host, binding.call, args, element, scopeName, runtime);
                };

                const confirmThenFire = () => {
                    if (!binding.confirm.message) {
                        return fire();
                    }

                    return runAction('ui.confirm', binding.confirm, { element })
                        .then((confirmed) => (confirmed ? fire() : null));
                };

                // 過快的觸發在這裡被丟棄（欄位則延後）；確認對話框也算在鎖定期間內
                const go = () => pacer.admit(element, minDelay, confirmThenFire);

                if (binding.debounce > 0) {
                    let timers = pending.get(element);

                    if (!timers) {
                        timers = new Map();
                        pending.set(element, timers);
                    }

                    timers.set(binding.slot, setTimeout(() => {
                        timers.delete(binding.slot);
                        go();
                    }, binding.debounce));

                    return;
                }

                return go();
            });
        });
    });
}

/**
 * 程式式入口，給 bundle 內部的 CGEvent 用。
 *
 * 屬性層做不到的事才走這條 —— 目前唯一的案例是「把客戶端狀態裡的
 * 一個陣列（表格勾選）塞進呼叫參數」。授權一樣過 permit()，
 * 所以模板還是真相。
 *
 * @param {Element} element 觸發元素，用來定位掛載點與命名空間
 */
export function callLinker(element, method, args) {
    const host = hostOf(element);

    if (!host) {
        console.warn('linker：這個元素不在任何 @linker 掛載點裡面', element);

        return Promise.resolve(null);
    }

    const { ok, name } = permit(element, 'state:write');

    return call(host, method, args || {}, element, ok ? name : null, runtimes.get(host) || {});
}

/**
 * 片段插入後重新掃描。
 *
 * 用事件而不是讓 renderBlade 直接 import 這支 —— linker.js 已經 import 了
 * renderBlade（render.fragment 動作要用），反過來再 import 會形成循環。
 */
/**
 * 從離線恢復：只刷新**明確標記**為可重抓的讀取。
 *
 *   <button data-linker-call="show" data-linker-refresh-on-reconnect>重新整理</button>
 *
 * 寫入（新增、儲存、刪除）一律不自動重送：斷線那次可能其實已經寫進去了，
 * 刪除前的確認也只代表「當下」的同意。帶 data-linker-confirm 的元素就算標了也不會跑。
 */
export function refreshOnReconnect(root = document) {
    if (!root?.querySelectorAll) {
        return;
    }

    root.querySelectorAll('[data-linker-refresh-on-reconnect][data-linker-call]').forEach((element) => {
        if (element.closest?.('[data-linker-ref-dom]') || element.hasAttribute('data-linker-confirm')) {
            return;
        }

        let args = {};

        try {
            const parsed = JSON.parse(element.getAttribute('data-linker-args') || '{}');
            args = parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? parsed : {};
        } catch {
            args = {};
        }

        callLinker(element, element.dataset.linkerCall, args);
    });
}

connectivity.onChange((online) => {
    if (online) {
        refreshOnReconnect(document);
    }
});

document.addEventListener('cg:rendered', (event) => {
    applySeeds(event.detail.root);
    bindLinker(event.detail.root);
});

// 種子先貼、再綁事件：複製出來的按鈕要在同一輪被綁到
window.addEventListener('DOMContentLoaded', () => {
    // 開頁時就已經離線（從快取或 bfcache 回來）也要亮提示
    connectivity.paint();
    applySeeds(document);
    bindLinker(document);
});

export default bindLinker;
