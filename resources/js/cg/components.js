import { bindModals } from './modal.js';
import { bindTabs } from './tabs.js';
import { bindTables } from './table.js';
import { bindTreeViews } from './treeView.js';
import { bindFloating } from './floating.js';
import { bindSearchInputs } from './searchInput.js';
import { bindComboboxes } from './combobox.js';
import { bindToggles } from './toggle.js';
import { bindSliders } from './slider.js';
import { bindRatings } from './rating.js';
import { bindColorPickers } from './colorPicker.js';
import { bindCarousels } from './carousel.js';
import { bindSkipLinks } from './skipLink.js';
import { bindDatePickers } from './datePicker.js';
import { bindRichTextEditors } from './richTextEditor.js';
import { bindCharts, registerChartDriver, registerChartHook, waitForChartDriver } from './chart/index.js';
// data-state-* 宣告式綁定（Modal 開關、可關閉的 Alert…都靠它）。不在 bindComponents 裡呼叫，
// 由頁面入口在 bindComponents 之前執行一次，與 renderBlade 共用同一份實作。
import { bindState } from './stateBind.js';

/**
 * Public package entrypoint. Every binder is idempotent and also observes
 * cg:rendered for fragments inserted after this initial pass.
 */
export function bindComponents(root = document) {
    bindModals(root);
    bindTabs(root);
    bindTables(root);
    bindTreeViews(root);
    bindFloating(root);
    bindSearchInputs(root);
    bindComboboxes(root);
    bindToggles(root);
    bindSliders(root);
    bindRatings(root);
    bindColorPickers(root);
    bindCarousels(root);
    bindSkipLinks(root);
    bindDatePickers(root);
    bindRichTextEditors(root);
    bindCharts(root);
}

export {
    bindCarousels,
    bindCharts,
    bindColorPickers,
    bindComboboxes,
    bindDatePickers,
    bindFloating,
    bindModals,
    bindRatings,
    bindRichTextEditors,
    bindSearchInputs,
    bindSkipLinks,
    bindSliders,
    bindState,
    bindTables,
    bindTabs,
    bindToggles,
    bindTreeViews,
    registerChartDriver,
    registerChartHook,
    waitForChartDriver,
};

export default bindComponents;
