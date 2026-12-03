import CGEvent from '../../cg/Events/Event.js';
import { swapPage } from '../navigate.js';

/**
 * MenuNavigateEvent —— 選單以 render-blade 換頁。
 *
 * 只有 MenuViewComposer 標記為「可 render-blade」的項目才會掛上這個事件；
 * 其餘（登出、外部連結、還沒支援的模組）仍是一般 <a>，正常導頁。
 *
 * 這是刻意的：換頁靠伺服器渲染片段，controller 沒有 CanRenderCallSafely
 * 就不該假裝支援，否則點下去只會拿到 422。
 */
function MenuNavigateEvent() {
    CGEvent.call(this, MenuNavigateEvent.eventName);
}

MenuNavigateEvent.eventName = 'menuNavigate';

MenuNavigateEvent.prototype = Object.create(CGEvent.prototype);
MenuNavigateEvent.prototype.constructor = MenuNavigateEvent;

MenuNavigateEvent.prototype.handle = function (element) {
    const params = {};

    // data-param-* → params，與 renderBlade 事件的慣例一致
    Object.keys(element.dataset).forEach((key) => {
        if (key.startsWith('param') && key !== 'param') {
            const name = key.slice(5);
            params[name.charAt(0).toLowerCase() + name.slice(1)] = element.dataset[key];
        }
    });

    return swapPage(element, params);
};

CGEvent.register(MenuNavigateEvent);

export default MenuNavigateEvent;
