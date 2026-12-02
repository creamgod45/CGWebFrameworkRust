/**
 * page 模式換頁的網址列與上一頁行為。
 *
 * 兩個進入點共用：navigate.js 的 swapPage()（程式式，給 CGEvent 用）與
 * renderBlade.js 的 afterPageSwap()（宣告式的 @renderBlade page）。
 * 獨立成一支是因為那兩支互相 import 會形成循環。
 */

/**
 * 把「現在這一頁」也標記成 cgPage。
 *
 * 少了這一步的症狀是**第一次換頁之後按上一頁，畫面不會回去**：
 *
 *   entry A  /issue/index      state = null      ← 一般導頁進來的
 *   entry B  /issue/view/3     state = {cgPage}  ← pushState 推的
 *
 * 按上一頁時 popstate 拿到的是**目的地** A 的 state，也就是 null，
 * 下面的 handler 就不會 reload —— 網址退回 /issue/index，但 body 還是
 * 換過去的明細頁。使用者看到的是「上一頁壞掉了」。
 *
 * 所以第一次推之前先用 replaceState 把 A 也標起來，兩個方向都會 reload。
 */
function markCurrent() {
    const current = window.history.state;

    if (current && current.cgPage) {
        return;
    }

    window.history.replaceState(
        { ...(current || {}), cgPage: true },
        '',
        window.location.href
    );
    markNavigationEntry();
}

/**
 * 同一個標記也寫進 Navigation API 的 entry state。
 *
 * tabBusy.js 用 navigation.reload() 讓分頁顯示載入中，進行期間
 * history.state 會是 null；如果使用者剛好在那時按上一頁，這一筆的
 * history.state 就還原不回來。navigation state 不受 reload 影響，
 * popstate 時兩邊都看，誰有標記都算。
 */
function markNavigationEntry() {
    try {
        const entry = window.navigation?.currentEntry;

        if (entry && !entry.getState()?.cgPage) {
            window.navigation.updateCurrentEntry({ state: { ...(entry.getState() || {}), cgPage: true } });
        }
    } catch {
        // 不支援或 state 無法序列化：只靠 history.state
    }
}

/**
 * 換頁完成後推進網址列。
 *
 * @param {string} url 目標網址。沒有就不推 —— 按鈕觸發的整頁替換沒有「換到哪」可言
 */
export function pushPage(url) {
    if (!url) {
        return;
    }

    markCurrent();
    window.history.pushState({ cgPage: true }, '', url);
    markNavigationEntry();
}

/**
 * 上一頁不做局部還原 —— body 已經被換掉，要精準還原成本高且容易出錯。
 * 直接重新載入該網址，行為與使用者預期一致。
 */
window.addEventListener('popstate', (event) => {
    let marked = Boolean(event.state && event.state.cgPage);

    try {
        marked ||= Boolean(window.navigation?.currentEntry?.getState()?.cgPage);
    } catch {
        // 不支援就只看 history.state
    }

    if (marked) {
        window.location.reload();
    }
});

export default pushPage;
