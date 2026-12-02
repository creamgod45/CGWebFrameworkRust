/**
 * 互動最低送出間隔 —— 延緩過快的 Linker 請求。
 *
 * 間隔來自掛載點的 data-linker-min-delay（毫秒，伺服器依
 * config('linker.interaction.min_delay_seconds') 產生）。沒有這個屬性或為 0
 * 就完全不介入。
 *
 * 規則以「元素」為單位：
 *
 *   掛載後  arm()   —— 按鈕先 disabled，滿 delay 才 enable
 *   送出時  admit() —— 鎖住元素，直到「這次的工作做完」且「距送出已滿
 *                      delay」兩者都成立才解鎖
 *   鎖住時          —— 按鈕類的觸發直接丟棄（回傳 null）；
 *                      輸入欄位（INPUT / SELECT / TEXTAREA）不 disable，
 *                      只保留最後一次，解鎖時補送
 *
 * 欄位不丟棄是刻意的：select 的 change 被丟掉，伺服器就永遠不知道使用者
 * 最後選了什麼；disable 輸入框則會讓打字中的游標掉焦點。
 *
 * 與 withBusy() 的關係：withBusy 在請求期間也會 disable，並在結束時還原成
 * 「它開始時看到的值」—— 那時這裡已經 disable 了，所以它還原成 disabled，
 * 最後由這裡在時間到時還原成原本的值。兩邊各自記帳，不會互相蓋掉。
 */

const FIELD_TAGS = ['INPUT', 'SELECT', 'TEXTAREA'];

export function minDelayOf(host) {
    const ms = Number(host?.dataset?.linkerMinDelay ?? 0);

    return Number.isFinite(ms) && ms > 0 ? Math.floor(ms) : 0;
}

export function isField(element) {
    return FIELD_TAGS.includes(element?.tagName);
}

function defaultClock() {
    return globalThis.performance?.now?.() ?? Date.now();
}

/**
 * @param {{clock?: () => number, setTimer?: typeof setTimeout, clearTimer?: typeof clearTimeout}} options
 *        測試可注入時鐘與 timer
 */
export function createPacer({
    clock = defaultClock,
    setTimer = (fn, ms) => setTimeout(fn, ms),
    clearTimer = (id) => clearTimeout(id),
} = {}) {
    const states = new WeakMap();

    function stateOf(element, delay) {
        let state = states.get(element);

        if (!state) {
            state = {
                delay,
                readyAt: 0,
                busy: false,
                held: false,
                wasDisabled: false,
                field: isField(element),
                trailing: null,
                timer: null,
            };
            states.set(element, state);
        }

        state.delay = delay;

        return state;
    }

    function hold(element, state) {
        if (state.held) {
            return;
        }

        state.held = true;

        if (!state.field && 'disabled' in element) {
            state.wasDisabled = element.disabled;
            element.disabled = true;
        }
    }

    function release(element, state) {
        if (state.held) {
            state.held = false;

            if (!state.field && 'disabled' in element) {
                element.disabled = state.wasDisabled;
            }
        }

        const next = state.trailing;
        state.trailing = null;

        if (next) {
            admit(element, state.delay, next);
        }
    }

    /** 等到 readyAt 再解鎖；已經到了就同步解鎖 */
    function schedule(element, state) {
        if (state.timer !== null) {
            clearTimer(state.timer);
            state.timer = null;
        }

        const remaining = state.readyAt - clock();

        if (remaining <= 0) {
            release(element, state);

            return;
        }

        state.timer = setTimer(() => {
            state.timer = null;

            if (!state.busy) {
                schedule(element, state);
            }
        }, remaining);
    }

    /** 掛載當下呼叫：滿 delay 之前不准送 */
    function arm(element, delay) {
        if (delay <= 0 || states.has(element)) {
            return;
        }

        const state = stateOf(element, delay);

        state.readyAt = clock() + delay;
        hold(element, state);
        schedule(element, state);
    }

    /**
     * 通過節奏檢查才執行 task。
     *
     * @param {() => Promise<unknown>|unknown} task
     * @returns {Promise<unknown>} task 的結果；被丟棄或延後時為 null
     */
    async function admit(element, delay, task) {
        if (delay <= 0) {
            return task();
        }

        const state = stateOf(element, delay);

        if (state.busy || clock() < state.readyAt) {
            if (state.field) {
                // 只留最後一次：延後送的永遠是欄位最新的值
                state.trailing = task;
            }

            return null;
        }

        state.busy = true;
        state.readyAt = clock() + delay;
        hold(element, state);

        try {
            return await task();
        } finally {
            state.busy = false;
            schedule(element, state);
        }
    }

    return { arm, admit };
}
