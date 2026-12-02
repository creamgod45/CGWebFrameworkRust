import { report } from './debug.js';

/**
 * renderBlade 的客戶端狀態存放區 —— 只活在這個分頁的這一次載入。
 *
 * 這個模組不掛 window。頁面只能透過 data-state-*（stateBind.js）碰到它，
 * 而那條路要先過 data-render-blade-object 的允許清單（renderObject.js）。
 * bundle 內部的模組直接 import。
 *
 * 為什麼需要它：
 *   renderBlade 是把整段 HTML 換掉，被換掉的節點連同它身上的 JS 變數一起消失。
 *   片段自己記不住「使用者剛剛展開了哪一列」，重新渲染後全部歸零。
 *   把狀態放在片段外面（這裡），重新渲染後再讀回來，才接得上。
 *
 * 生命週期（刻意選最短的那個）：
 *   活著 —— components / isolated / toast 重新渲染、page 模式換頁（body 換掉，
 *            document 還是同一份，見 navigate.js）
 *   丟掉 —— 重新整理、關分頁、真正的整頁導頁、上一頁（popstate 會 reload）
 *
 * 設計取捨：
 *   - 純記憶體，不碰 sessionStorage / localStorage。理由不是實作省事，是語意：
 *     只要寫進 storage，重新整理就會留下來，而這裡要的正是「重整即丟」。
 *     順帶三個好處：DevTools 的 Storage 乾乾淨淨、同電腦換帳號不會殘留、
 *     分頁之間天然互不相干（記憶體本來就跨不過去）。
 *   - 不做跨分頁同步。沒有 storage 事件、沒有 BroadcastChannel。
 *     兩個分頁 = 兩份互不相干的狀態，這是規格不是限制。
 *   - 丟棄寫明在 pagehide／bfcache 還原上，不是「靠變數自己消失」。
 *     bfcache 會把整個 JS heap 原封不動還原，不明講就會冒出一份舊狀態。
 *   - 值一律走 JSON 深拷貝。存進去之後呼叫端再改原物件不會偷偷影響已存的值，
 *     行為跟之前的 storage 版本一致，換掉底層不會咬到人。
 */

/** key → JSON 字串。用字串而不是直接放物件，是為了保證存取兩端都拿到快照 */
let store = new Map();

/** key → Set<fn>，'*' 是全部異動都收 */
const listeners = new Map();

function notify(key, value, previous) {
    [listeners.get(key), listeners.get('*')].forEach((set) => {
        if (!set) {
            return;
        }

        Array.from(set).forEach((fn) => {
            try {
                fn(value, key, previous);
            } catch (error) {
                // 一個訂閱者爆掉不該讓其他訂閱者收不到
                report(error, { scope: 'renderBlade.state', request: { key: key } });
            }
        });
    });

    // 片段裡的 inline script 不方便 import，改聽 DOM 事件
    document.dispatchEvent(new CustomEvent('cg:state', {
        detail: { key: key, value: value, previous: previous },
        bubbles: true,
    }));
}

function readRaw(key) {
    const raw = store.get(key);

    if (raw === undefined) {
        return undefined;
    }

    try {
        return JSON.parse(raw);
    } catch (error) {
        // 理論上進不來（寫入時已經 stringify 成功過），真的壞了就丟掉
        store.delete(key);
        return undefined;
    }
}

const state = {
    /** 保存位置只有一種，留著這個欄位是給除錯訊息用 */
    get driver() {
        return 'memory';
    },

    has(key) {
        return store.has(key);
    },

    get(key, fallback) {
        const value = readRaw(key);
        return value === undefined ? fallback : value;
    },

    /** 寫入並通知訂閱者；序列化不了回 false，不丟例外中斷呼叫端 */
    set(key, value) {
        if (value === undefined) {
            return state.remove(key);
        }

        let raw;

        try {
            raw = JSON.stringify(value);
        } catch (error) {
            console.warn('renderBlade.state：' + key + ' 無法序列化，略過', error);
            return false;
        }

        const previous = readRaw(key);

        store.set(key, raw);
        notify(key, value, previous);

        return true;
    },

    /** 物件淺層合併，省掉 get → 展開 → set 三步 */
    merge(key, patch) {
        const current = state.get(key);
        const base = (current && typeof current === 'object' && !Array.isArray(current)) ? current : {};

        return state.set(key, Object.assign({}, base, patch));
    },

    /** 用現值算新值：state.update('count', (n = 0) => n + 1) */
    update(key, updater) {
        return state.set(key, updater(state.get(key)));
    },

    remove(key) {
        const previous = readRaw(key);

        store.delete(key);

        if (previous !== undefined) {
            notify(key, undefined, previous);
        }

        return true;
    },

    keys() {
        return Array.from(store.keys());
    },

    all() {
        const result = {};

        store.forEach((raw, key) => {
            result[key] = readRaw(key);
        });

        return result;
    },

    /** 全清並逐一通知訂閱者。登出、切換帳號這種時機用這支 */
    clear() {
        state.keys().forEach((key) => state.remove(key));
    },

    /**
     * 不通知的整份丟棄。頁面要走了（或從 bfcache 還原）時用，
     * 這時候通知沒有意義：要收通知的節點跟著頁面一起沒了。
     */
    discard() {
        store = new Map();
    },

    /**
     * 訂閱單一 key，或用 '*' 收全部。回傳解除訂閱的函式：
     *   const off = state.subscribe('panel.tab', (value) => paint(value));
     *
     * 片段裡訂閱要自己收：下次渲染會把節點換掉，listener 卻還活著。
     */
    subscribe(key, fn) {
        if (!listeners.has(key)) {
            listeners.set(key, new Set());
        }

        listeners.get(key).add(fn);

        return () => {
            const set = listeners.get(key);

            if (!set) {
                return;
            }

            set.delete(fn);

            if (!set.size) {
                listeners.delete(key);
            }
        };
    },

    /**
     * 命名空間版本，讓片段各管各的，不用自己拼 key：
     *   const s = state.scope('customerPanel');
     *   s.set('tab', 'detail');            // 實際存成 'customerPanel:tab'
     */
    scope(name) {
        const head = name + ':';
        const at = (key) => head + key;
        const mine = () => state.keys().filter((key) => key.indexOf(head) === 0);

        return {
            get driver() {
                return 'memory';
            },
            has: (key) => state.has(at(key)),
            get: (key, fallback) => state.get(at(key), fallback),
            set: (key, value) => state.set(at(key), value),
            merge: (key, patch) => state.merge(at(key), patch),
            update: (key, updater) => state.update(at(key), updater),
            remove: (key) => state.remove(at(key)),
            keys: () => mine().map((key) => key.slice(head.length)),
            all: () => {
                const result = {};

                mine().forEach((key) => {
                    result[key.slice(head.length)] = state.get(key);
                });

                return result;
            },
            clear: () => mine().forEach((key) => state.remove(key)),
            subscribe: (key, fn) => (key === '*'
                ? state.subscribe('*', (value, full, previous) => {
                    if (full.indexOf(head) === 0) {
                        fn(value, full.slice(head.length), previous);
                    }
                })
                : state.subscribe(at(key), fn)),
            scope: (child) => state.scope(at(child)),
        };
    },
};

/**
 * 明確的丟棄點一：頁面要離開了（重新整理、關分頁、整頁導頁）。
 * 用 pagehide 而不是 beforeunload —— 後者在手機 Safari 常常不觸發，
 * 而且會擋掉 bfcache。
 */
window.addEventListener('pagehide', () => state.discard());

/**
 * 明確的丟棄點二：從 bfcache 還原。
 * 上一頁／下一頁時瀏覽器會把整個 JS heap 原封不動搬回來，這個 Map 也會
 * 跟著復活。不清掉的話使用者會看到一份「上輩子」的狀態，而且它跟畫面上
 * 剛還原的 DOM 未必對得起來。還原視同新的一次載入。
 */
window.addEventListener('pageshow', (event) => {
    if (event.persisted) {
        state.discard();
    }
});

// 刻意不掛 window：唯一的對外入口是 data-state-*（見 stateBind.js），
// 而那條路要先過 data-render-blade-object 的允許清單。
// 頁面上的 inline script、devtools console、第三方腳本都碰不到這個物件。
export default state;
