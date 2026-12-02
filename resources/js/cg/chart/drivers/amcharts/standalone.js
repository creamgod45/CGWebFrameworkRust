/**
 * 單檔互動 HTML 的入口：由 exporting.js 以 `?worker&url` 引用，Vite 會把這支
 * 連同 amCharts 打包成一支 classic script，匯出時整支內嵌進 .html。
 *
 * 讀 <script data-chart-payload> 的 { spec, rows }，掛到 [data-chart-standalone]。
 * 不帶匯出、資料來源、同步、hook —— 只有圖表本身的互動。
 */
import { mount } from './engine.js';

async function boot() {
    const element = document.querySelector('[data-chart-standalone]');
    const payload = document.querySelector('[data-chart-payload]');

    if (!element || !payload) return;

    const { spec, rows } = JSON.parse(payload.textContent || '{}');
    const controller = await mount(element, spec, rows || []);
    const buttons = [...element.querySelectorAll('[data-chart-range]')];

    buttons.forEach((button) => {
        button.addEventListener('click', () => {
            controller.preset(button.dataset.chartRange);
            buttons.forEach((other) => other.setAttribute('aria-pressed', String(other === button)));
        });
    });
}

boot().catch((error) => {
    const status = document.querySelector('[data-chart-status]');

    if (status) {
        status.hidden = false;
        status.textContent = '圖表載入失敗：' + error.message;
    }

    console.error(error);
});
