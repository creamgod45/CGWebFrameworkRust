/**
 * 單檔互動 HTML 的文件組裝（純函式，不碰 DOM、不載 amCharts，Node 測試可直接引用）。
 */

/** 只接受明確的顏色字串，其餘一律白底（透明底在多數看圖軟體會變黑底、黑字全部看不見）。 */
export function exportBackground(spec) {
    const value = spec.style?.background;

    return /^#[0-9a-f]{3,8}$|^rgba?\(/i.test(value || '') ? value : '#ffffff';
}

/** 互動 HTML 裡用不到、或離開原頁面就無法運作的設定。 */
const PAGE_ONLY_KEYS = ['export', 'source', 'refresh', 'sync', 'hook'];

/** 規格去掉只屬於原頁面的部分（資料來源、同步、hook、匯出選單）。 */
export function standaloneSpec(spec) {
    const next = { ...spec };

    PAGE_ONLY_KEYS.forEach((key) => { delete next[key]; });

    return next;
}

function escapeHtml(value) {
    return String(value).replace(/[&<>"']/g, (char) => ({
        '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
    })[char]);
}

/** 放進 <script> 的 JSON：`<` 轉成 \u003c，避免資料裡的 </script> 提早結束標籤。 */
function scriptJson(value) {
    return JSON.stringify(value)
        .replace(/</g, '\\u003c')
        .replace(/\u2028/g, '\\u2028')
        .replace(/\u2029/g, '\\u2029');
}

/**
 * 組出完整 HTML 文件。純函式（不碰 DOM），方便測試。
 *
 * @param {{ spec: object, rows: Array, script: string, title?: string, height?: string, readout?: boolean }} input
 */
export function standaloneDocument({ spec, rows, script, title = '', height = '420px', readout = false }) {
    const payload = { spec: standaloneSpec(spec), rows };
    const ranges = spec.time?.ranges || [];
    const background = exportBackground(spec);
    const safeHeight = /^[\d.]+(px|rem|em|vh|%)$/.test(String(height)) ? height : '420px';
    // 程式碼裡如果出現 </script（字串或註解），在 HTML 裡會提早結束標籤
    const code = String(script).replace(/<\/script/gi, '<\\/script');

    return `<!DOCTYPE html>
<html lang="zh-Hant">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="generator" content="CGWebFramework chart export">
<title>${escapeHtml(title || spec.export?.filename || 'chart')}</title>
<style>
  :root { color-scheme: light; }
  body { margin: 0; padding: 24px; background: ${background}; color: #0f172a;
         font-family: ${spec.style?.fontFamily ? `"${escapeHtml(spec.style.fontFamily)}", ` : ''}system-ui, -apple-system, "Segoe UI", "PingFang TC", "Microsoft JhengHei", sans-serif; }
  .cg-chart { max-width: 1200px; margin: 0 auto; }
  .cg-chart__title { margin: 0 0 12px; font-size: 18px; font-weight: 600; }
  .cg-chart__toolbar { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 8px; }
  .cg-chart__toolbar button { border: 1px solid #cbd5e1; background: #fff; color: #334155; border-radius: 6px;
         padding: 4px 10px; font: inherit; font-size: 12px; cursor: pointer; }
  .cg-chart__toolbar button:hover { background: #f1f5f9; }
  .cg-chart__toolbar button[aria-pressed="true"] { background: #0f172a; border-color: #0f172a; color: #fff; }
  .cg-chart__canvas { width: 100%; height: ${safeHeight}; }
  .cg-chart__readout { display: grid; gap: 4px; margin-top: 8px; min-height: 2rem; padding: 8px;
         border-radius: 6px; background: #f8fafc; font-size: 12px; }
  .cg-chart__readout-title { font-weight: 600; }
  .cg-chart__readout-row { display: flex; align-items: center; gap: 8px; }
  .cg-chart__readout-row strong { margin-left: auto; font-variant-numeric: tabular-nums; }
  .cg-chart__swatch { display: inline-block; width: 10px; height: 10px; border-radius: 999px; }
  .cg-chart__status { margin-top: 8px; padding: 8px; border-radius: 6px; background: #fff1f2; color: #be123c; font-size: 12px; }
</style>
</head>
<body>
<main class="cg-chart" data-chart-standalone>
${title ? `  <h1 class="cg-chart__title">${escapeHtml(title)}</h1>\n` : ''}${ranges.length ? `  <div class="cg-chart__toolbar" role="group" aria-label="時間範圍">${ranges
        .map((range) => `<button type="button" data-chart-range="${escapeHtml(range)}">${escapeHtml(range === 'all' ? '全部' : range)}</button>`)
        .join('')}</div>\n` : ''}  <div class="cg-chart__canvas" data-chart-canvas></div>
${readout ? '  <div class="cg-chart__readout" data-chart-readout aria-live="polite"></div>\n' : ''}  <div class="cg-chart__status" data-chart-status hidden></div>
</main>
<script type="application/json" data-chart-payload>${scriptJson(payload)}</script>
<script>${code}</script>
</body>
</html>
`;
}
