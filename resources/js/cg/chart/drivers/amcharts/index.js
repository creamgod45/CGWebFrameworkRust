import manifest from './driver.json' with { type: 'json' };

/** amCharts 5 驅動。本體約 1MB，所以只在圖表進入視窗時才動態載入。 */
export default {
    ...manifest,
    load: async () => {
        const engine = await import('./engine.js');

        return {
            ...engine,
            // 匯出模組（含 PDF 字型與互動 HTML）只有開了匯出的圖才載入
            mount: (element, spec, rows, options = {}) => engine.mount(element, spec, rows, {
                exporting: () => import('./exporting.js'),
                loadJson: () => import('@amcharts/amcharts5/plugins/json'),
                ...options,
            }),
        };
    },
};
