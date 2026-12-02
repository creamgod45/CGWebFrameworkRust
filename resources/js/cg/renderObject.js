/**
 * render-blade 物件：宣告式的授權邊界。
 *
 *   <section data-render-blade-object="customerPanel"
 *            data-render-allow="render state:read state:write">
 *       …裡面的 data-cg-event="renderBlade" / data-state-* 才會生效…
 *   </section>
 *
 * 為什麼要這一層：
 *   renderBlade 與狀態都不再掛在 window 上，模組外面沒有任何入口。
 *   剩下的入口只有 HTML 屬性，那就把「誰可以做什麼」也寫在 HTML 上 ——
 *   看一眼模板就知道這塊區域被允許做哪些事，不用去追 JS。
 *
 * 規則：
 *   - 觸發元素要嘛自己帶 data-render-blade-object，要嘛在某個帶著它的祖先裡面。
 *     沒有 → 拒絕。
 *   - 動作要列在該物件的 data-render-allow 裡。沒列 → 拒絕。
 *   - 巢狀時最近的祖先說了算，不會繼承外層的允許清單。內層物件想要什麼
 *     就自己寫什麼，避免「外層開了 state:write，內層跟著莫名其妙有權限」。
 *   - 拒絕一律是「不執行 + console.warn」，不丟例外：漏寫一個屬性不該讓整頁掛掉，
 *     但也不能安靜到查不出來。
 *
 * 物件名稱同時就是狀態的命名空間，所以同一個片段渲染在兩個物件裡，
 * 狀態不會互相蓋。
 */

/** 目前有意義的動作。列在這裡只是為了打錯字時能警告 */
export const ACTIONS = ['render', 'state:read', 'state:write'];

/**
 * 往上找最近的 render-blade 物件。
 * closest() 會停在 shadow root，isolated 模式的片段就在 shadow 裡，
 * 所以碰到邊界要自己跳到 host 再往上找。
 */
export function objectOf(element) {
    let node = element;

    while (node) {
        if (node.nodeType === Node.ELEMENT_NODE) {
            const found = node.closest('[data-render-blade-object]');

            if (found) {
                return found;
            }

            node = node.getRootNode();
            continue;
        }

        // ShadowRoot → 跳出去從 host 繼續；Document → 到頂了
        node = node.host || null;
    }

    return null;
}

/** data-render-allow="render state:write" → ['render', 'state:write']；逗號與空白都當分隔 */
function allowList(host) {
    return (host.dataset.renderAllow || '')
        .split(/[\s,]+/)
        .filter(Boolean);
}

/**
 * element 能不能做 action。
 *
 * @returns {{ok: boolean, name: string|null, host: Element|null}}
 *          ok 為 true 時 name 是物件名稱，也就是狀態命名空間
 */
export function permit(element, action) {
    const host = objectOf(element);

    if (!host) {
        console.warn(
            'render-blade：' + action + ' 被拒絕 —— 這個元素不在任何 '
            + 'data-render-blade-object 裡面',
            element
        );

        return { ok: false, name: null, host: null };
    }

    const name = host.dataset.renderBladeObject || '';

    if (!name) {
        console.warn('render-blade：data-render-blade-object 需要名稱（狀態命名空間用它）', host);
        return { ok: false, name: null, host: host };
    }

    const allowed = allowList(host);
    const unknown = allowed.filter((item) => ACTIONS.indexOf(item) === -1);

    if (unknown.length) {
        console.warn('render-blade：data-render-allow 有不認得的動作 ' + unknown.join(' '), host);
    }

    if (allowed.indexOf(action) === -1) {
        console.warn(
            'render-blade：' + action + ' 被拒絕 —— 物件 "' + name + '" 的 '
            + 'data-render-allow 只有 [' + allowed.join(' ') + ']',
            element
        );

        return { ok: false, name: name, host: host };
    }

    return { ok: true, name: name, host: host };
}

export default permit;
