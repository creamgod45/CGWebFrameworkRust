/**
 * 讓瀏覽器分頁顯示「載入中」（分頁上的轉圈、網址列的停止鍵）。
 *
 * 為什麼要：renderBlade 換一大塊 DOM 時主執行緒會被卡住，頁面裡用 JS / CSS
 * 畫的指示條在那段期間會停格；分頁上的轉圈是瀏覽器自己畫的，不受影響，
 * 使用者看得出「還在忙」而不是「當掉了」。
 *
 * 做法：Navigation API 的 navigation.reload() + intercept()。intercept 交出
 * 一個 Promise，在它結束前瀏覽器把這次當成真的在載入。選 reload 而不是
 * navigate()：不新增歷史紀錄、網址不變、不捲動、不移焦點。
 *
 * 已知副作用與處理：
 *   - 進行中 history.state 會變成 null（規格如此）。結束時還原；中途被
 *     上一頁打斷則還原不了，所以 pageHistory.js 另外把 cgPage 記在
 *     navigation state（reload 會保留它）
 *   - 中途 pushState（page 模式換頁）、使用者按停止或上一頁都會中止這次
 *     「載入」—— 只是轉圈提早停，不影響請求本身
 *   - 不支援 Navigation API 的瀏覽器什麼都不做，頂端指示條照舊
 *
 * 關掉：<html data-cg-tab-busy="off">
 */

let active = null;
let listening = false;

/**
 * 被 reload 洗掉之前的 history.state。跨好幾次忙碌保留：上一次的 reload
 * 還沒結束就開下一次的話，那時讀到的已經是 null，不能拿來還原。
 */
let saved = null;

function api() {
    const navigation = globalThis.navigation;

    return navigation
        && typeof navigation.reload === 'function'
        && typeof navigation.addEventListener === 'function'
        ? navigation
        : null;
}

export function supported() {
    return api() !== null;
}

function enabled() {
    return globalThis.document?.documentElement?.dataset?.cgTabBusy !== 'off';
}

function listen(navigation) {
    if (listening) {
        return;
    }

    listening = true;

    navigation.addEventListener('navigate', (event) => {
        const token = event.info && event.info.cgTabBusy;

        if (!active || token !== active.token || !event.canIntercept) {
            return;
        }

        event.intercept({
            focusReset: 'manual',
            scroll: 'manual',
            handler: () => active ? active.promise : undefined,
        });
    });
}

/** 開始忙碌。已經在忙就不重開（計數由 progress.js 管） */
export function begin() {
    const navigation = api();

    if (active || !navigation || !enabled()) {
        return false;
    }

    let resolve;
    const promise = new Promise((done) => {
        resolve = done;
    });

    const state = {
        token: Math.random().toString(36).slice(2),
        promise,
        resolve,
    };

    if (!saved) {
        saved = {
            key: navigation.currentEntry?.key ?? null,
            value: globalThis.history?.state ?? null,
        };
    }

    active = state;
    listen(navigation);

    try {
        const result = navigation.reload({ info: { cgTabBusy: state.token } });

        // 被中止（換頁、停止鍵、上一頁）是正常的，不能變成 unhandledrejection
        result.committed?.catch(() => {});
        result.finished?.catch(() => {}).finally(() => {
            if (active === state) {
                active = null;
            }

            // 後面又開了一次忙碌就交給那一次收尾
            if (!active) {
                restore(navigation);
            }
        });
    } catch {
        active = null;

        return false;
    }

    return true;
}

/** 結束忙碌 */
export function end() {
    const state = active;

    if (!state) {
        return;
    }

    active = null;
    state.resolve();
}

/**
 * 把 reload 洗掉的 history.state 放回去。
 * 只在還停在同一筆紀錄時做 —— 中途換頁的話，現在的 state 屬於新的那頁。
 */
function restore(navigation) {
    const snapshot = saved;
    saved = null;

    if (!snapshot || snapshot.value === null || !globalThis.history) {
        return;
    }

    if (snapshot.key !== null && navigation.currentEntry?.key !== snapshot.key) {
        return;
    }

    try {
        globalThis.history.replaceState(snapshot.value, '', globalThis.location.href);
    } catch {
        // state 無法序列化之類的狀況：放棄還原，不影響畫面
    }
}

export default { begin, end, supported };
