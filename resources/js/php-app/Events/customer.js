import CGEvent from '../../cg/Events/Event.js';
import { swapPage } from '../navigate.js';

/**
 * 客戶頁剩下的兩支事件：整頁換頁。
 *
 * 原本這裡還有 customerSave / customerEdit / customerReset / customerDelete，
 * 已經全部換成 CustomerLinker 的 #[Computable] 方法 —— 模板上寫
 * data-linker-call 就好，不需要對應的 JS。對照表見
 * docs/Linker/customer-refactor.md。
 *
 * 為什麼這兩支留著：它們做的是「換整頁」，那是 renderBlade 的 page 模式，
 * 沒有業務決策。搬去 linker 只會多繞一層。
 *
 * 判準：**只有需要伺服器做業務決策的互動才進 linker。**
 */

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

/**
 * 檢視：page 模式換掉整個 body，再由 renderBladeAuto 接手渲染明細容器 ——
 * 兩段是自動串起來的，這裡不用管第二段。
 *
 * 觸發元素是 <a href>，所以中鍵開新分頁與無 JS 的情況仍然走正常導頁。
 */
export const CustomerViewEvent = make('customerView', function (element) {
    if (!element.dataset.paramId) {
        console.warn('customerView：缺少 data-param-id');
        return null;
    }

    return swapPage(element, { id: element.dataset.paramId, mode: 'page' });
});

/** 與 customerView 對稱：page 模式換回列表，不帶 id */
export const CustomerIndexEvent = make('customerIndex', function (element) {
    return swapPage(element, { mode: 'list' });
});
