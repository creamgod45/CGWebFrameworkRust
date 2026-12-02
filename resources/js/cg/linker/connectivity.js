/**
 * 連線狀態：全站離線提示的開關。
 *
 * 兩個訊號來源，因為 navigator.onLine 不可靠（只代表「有網卡連著」，
 * 路由器斷了上游、伺服器掛了它都還是 true）：
 *
 *   1. 瀏覽器的 online / offline 事件 —— 拔網路線、開飛航模式會即時反應
 *   2. linker 呼叫的結果 —— fetch 失敗 = 離線；拿到任何 HTTP 回應 = 連得到
 *
 * 畫面上做兩件事，文字都不在這裡：
 *   - <html data-cg-offline> 讓 CSS 自己決定要怎麼變
 *   - [data-cg-offline-banner] 的 hidden 開關；提示文字在 Blade 模板裡（語系檔），
 *     不從伺服器或錯誤物件拿
 *
 * **不碰使用者的輸入、不寫 localStorage。** 斷線時欄位的值本來就在 DOM 上，
 * 什麼都不做就是最安全的保留方式；寫進持久儲存會讓資料留在共用電腦上、登出後還在。
 *
 * 從離線恢復時呼叫 onChange 的監聽者（linker.js 用來刷新標了
 * data-linker-refresh-on-reconnect 的**讀取**）—— 寫入一律不自動重送。
 */
export const OFFLINE_ATTRIBUTE = 'data-cg-offline';
export const BANNER_SELECTOR = '[data-cg-offline-banner]';

export function createConnectivity({ win = globalThis, doc = globalThis.document } = {}) {
    let online = win?.navigator?.onLine !== false;
    const listeners = new Set();

    function paint() {
        if (!doc) {
            return;
        }

        doc.documentElement?.toggleAttribute?.(OFFLINE_ATTRIBUTE, !online);
        doc.querySelectorAll?.(BANNER_SELECTOR).forEach((banner) => {
            banner.hidden = online;
        });
    }

    function set(next) {
        if (next === online) {
            return;
        }

        online = next;
        paint();

        listeners.forEach((listener) => {
            try {
                listener(online);
            } catch (error) {
                console.warn('linker：連線狀態監聽器失敗', error);
            }
        });
    }

    win?.addEventListener?.('offline', () => set(false));
    win?.addEventListener?.('online', () => set(true));

    return {
        get online() {
            return online;
        },

        /** 一次 linker 呼叫的結果：network/offline 算斷線，其他任何回應都證明連得到 */
        observe(payload) {
            if (payload?.kind === 'network' && payload.reason === 'offline') {
                set(false);

                return;
            }

            set(true);
        },

        paint,

        /** @param {(online: boolean) => void} listener */
        onChange(listener) {
            listeners.add(listener);

            return () => listeners.delete(listener);
        },
    };
}
