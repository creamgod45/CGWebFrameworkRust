/**
 * amCharts 匯出：圖片／PDF／資料交給 amCharts Exporting 外掛；
 * html 則產生「單檔互動 HTML」—— 把 standalone.js 打包成的單一 script、
 * 圖表規格與目前資料塞進同一個 .html，離線雙擊打開仍能 tooltip、縮放、切換序列。
 *
 * 只由 drivers/amcharts/index.js 注入 engine，standalone 版引擎不會載入這支。
 */
import * as am5 from '@amcharts/amcharts5';
// Vite 會把 standalone.js 與它的所有相依（含動態 import）打包成一支 classic script，這裡拿到網址
import standaloneUrl from './standalone.js?worker&url';
import { safeKeys } from '../../spec.js';
import { exportBackground, standaloneDocument } from './standaloneDocument.js';

const PDF_FONTS = {
    'notosans-tc': () => import('@amcharts/amcharts5-fonts/notosans-tc'),
    'notosans-sc': () => import('@amcharts/amcharts5-fonts/notosans-sc'),
    'notosans-jp': () => import('@amcharts/amcharts5-fonts/notosans-jp'),
    'notosans-kr': () => import('@amcharts/amcharts5-fonts/notosans-kr'),
    'cairo-arabic': () => import('@amcharts/amcharts5-fonts/cairo-arabic'),
    'opensans-cyrillic': () => import('@amcharts/amcharts5-fonts/opensans-cyrillic'),
    'rubik-hebrew': () => import('@amcharts/amcharts5-fonts/rubik-hebrew'),
    'sarabun-thai': () => import('@amcharts/amcharts5-fonts/sarabun-thai'),
};

export async function createExporting(ctx, rows) {
    const { root, spec } = ctx;
    const exporting = await import('@amcharts/amcharts5/plugins/exporting');
    const names = {};

    if (spec.dateField) names[spec.dateField] = spec.label || 'date';
    if (spec.categoryField) names[spec.categoryField] = spec.categoryField;
    spec.series.forEach((series) => { names[series.key] = series.name; });

    const settings = {
        filePrefix: spec.export.filename || 'chart',
        dataSource: rows,
        dataFields: safeKeys(names).length ? names : undefined,
        dateFields: spec.dateField ? [spec.dateField] : undefined,
        dateFormat: 'yyyy-MM-dd',
        pdfOptions: { addURL: false },
        backgroundColor: am5.color(exportBackground(spec)),
        backgroundOpacity: 1,
    };

    if (spec.export.font && PDF_FONTS[spec.export.font]) {
        settings.pdfOptions.font = (await PDF_FONTS[spec.export.font]()).default;
    }

    return exporting.Exporting.new(root, settings);
}

/* 單檔互動 HTML ------------------------------------------------------- */

let scriptCache = null;

async function standaloneScript() {
    scriptCache ??= fetch(standaloneUrl).then((response) => {
        if (!response.ok) throw new Error('standalone chart script ' + response.status);

        return response.text();
    }).catch((error) => {
        scriptCache = null;
        throw error;
    });

    const script = await scriptCache;

    // dev server 回的是未打包的 ES module（還有 import），塞進 HTML 會跑不起來
    if (/^\s*import\s|\bimport\s*\(\s*["']\/@/m.test(script.slice(0, 4000))) {
        throw new Error('互動 HTML 匯出需要正式建置的資源（npm run build）');
    }

    return script;
}

function save(filename, content) {
    const url = URL.createObjectURL(new Blob([content], { type: 'text/html;charset=utf-8' }));
    const link = document.createElement('a');

    link.href = url;
    link.download = filename;
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** 下載單檔互動 HTML：以目前資料（含即時更新後的資料）為準。 */
export async function downloadStandalone({ spec, rows, element }) {
    const script = await standaloneScript();
    const title = element.querySelector('.cg-chart__title')?.textContent?.trim()
        || element.getAttribute('aria-label') || '';
    const height = element.style.getPropertyValue('--cg-chart-height').trim() || '420px';

    save((spec.export?.filename || 'chart') + '.html', standaloneDocument({
        spec,
        rows,
        script,
        title,
        height,
        readout: Boolean(element.querySelector('[data-chart-readout]')),
    }));
}
