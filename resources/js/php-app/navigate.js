/**
 * 以 render-blade 的 page 模式換頁。
 *
 * page 會整個換掉 document.body，換完之後 activate() 會掃 [data-render-auto]，
 * 頁面內需要非同步取得的區塊自動接力渲染。
 *
 * 觸發元素都應該是 <a href>：中鍵開新分頁、無 JS 時仍走正常導頁。
 */

import { renderBlade } from '../cg/renderBlade.js';
import { pushPage } from '../cg/pageHistory.js';

/**
 * @param {HTMLElement} element 觸發元素，需要 data-render-name 與（可選）href
 * @param {Object} params 傳給 renderCallSafely 的 params
 */
export function swapPage(element, params = {}) {
    const name = element.dataset.renderName;

    if (!name) {
        console.warn('swapPage：缺少 data-render-name', element);
        return Promise.resolve(null);
    }

    return renderBlade({
        name: name,
        method: 'page',
        params: params,
        element: element,
        // 伺服器靠它反解路由決定選單 isActive；沒有 href 就退回目前網址
        url: element.href || window.location.href,
    }).then((root) => {
        // 網址列要跟上，不然重新整理會停在原本那頁、上一頁也失效
        pushPage(element.href);

        window.scrollTo({ top: 0 });

        return root;
    });
}

export default swapPage;
