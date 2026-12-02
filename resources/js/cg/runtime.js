/**
 * 套件的完整前端入口：元件 + renderBlade + Linker。
 *
 * 本專案的 app.js 自己逐一 import 這些模組（還多了業務事件）；打包成
 * cg/component-framework 之後，使用者的 app.js 只要從
 * vendor/cg/component-framework/resources/js/runtime.js 匯入 boot，
 * 在 DOMContentLoaded 時呼叫 boot() 一次。
 *
 * 順序與 app.js 相同：錯誤回報、載入指示條要最先載入；notify 排在 renderBlade 之後。
 * linker.js 匯入時就會在 DOMContentLoaded 自己掃描 [data-linker-call]，
 * 並聽 cg:rendered 重掃，所以 boot() 不必再呼叫它。
 */
import './debug.js';
import './progress.js';
import CGEvent from './Events/Event.js';
import { renderBlade, renderBladeAuto, bindState } from './renderBlade.js';
import { renderTokenReady } from './renderToken.js';
import { bindLinker, callLinker } from './linker.js';
import { register as registerLinkerAction, within } from './linker/actions.js';
import { bindComponents } from './components.js';
import './notify.js';

/**
 * 頁面載入後呼叫一次。
 *
 * @param {ParentNode} root
 */
export function boot(root = document) {
    // 實例化並 init() 所有已註冊的 CGEvent，之後綁定 [data-cg-event]
    CGEvent.boot();
    CGEvent.bind(root);

    // 先綁 data-state-*，依賴本地狀態的元件第一次掛載就能讀到初值
    bindState(root);
    bindComponents(root);

    // 上一頁回來的頁面手上是用過的 render token，先換新的再渲染 [data-render-auto]
    return renderTokenReady().then(() => renderBladeAuto(root));
}

export {
    CGEvent,
    bindComponents,
    bindLinker,
    bindState,
    callLinker,
    registerLinkerAction,
    renderBlade,
    renderBladeAuto,
    within,
};

export default boot;
