/**
 * Chart 屬性契約（純函式，不依賴 DOM 與 amCharts，可直接用 node --test）。
 *
 * 單一事實來源是根節點的屬性：
 *   data-chart='{…}'            完整規格（PHP Chart 元件輸出）
 *   data-chart-type="line"      以下離散屬性「覆寫」規格同名欄位，
 *   data-chart-cursor="multi"   所以純 HTML／Blade 手寫也能完整使用，
 *   data-chart-zoom="x"         不需要 PHP 元件。
 *   data-chart-sync="group"
 *   data-chart-refresh="30"
 *   data-chart-source="loadSeries"
 *   data-chart-theme="dark"
 *   data-chart-legend="false"
 *   data-chart-legend-values="true"  圖例跟著游標顯示該點各序列的數值
 *   data-chart-empty-cursor="true"  沒有資料時仍顯示游標（預設隱藏）
 *   data-chart-driver="amcharts"   指定繪圖驅動（預設由 config／setDefaultChartDriver 決定）
 *   data-chart-zoom-out-button="false" amCharts 專屬：隱藏內建還原縮放按鈕（寫入 driverOptions.amcharts）
 *   data-chart-axis-tooltips="x"   amCharts 專屬：只顯示 X 軸游標值標籤（x／y／xy／none）
 *   data-chart-renderer="canvas"   amCharts 專屬：改用 canvas 繪製（預設 svg）
 *   data-chart-hook="name"
 */

export const TYPES = ['line', 'area', 'step', 'column', 'bar', 'scatter', 'pie', 'donut', 'gantt', 'raw'];
export const CURSORS = ['none', 'cross', 'horizontal', 'vertical', 'segment', 'multi'];
export const EXPORT_FORMATS = ['png', 'jpg', 'svg', 'pdf', 'csv', 'json', 'xlsx', 'print', 'html'];
export const RANGE_PRESETS = ['1D', '1W', '1M', '3M', '6M', '1Y', 'YTD', 'all'];
export const TIME_UNITS = ['millisecond', 'second', 'minute', 'hour', 'day', 'week', 'month', 'year'];
export const MARK_KINDS = ['line', 'band', 'date', 'period'];

const FALSE_WORDS = new Set(['false', '0', 'off', 'no']);

function truthy(value, fallback) {
    if (value === undefined || value === null || value === '') {
        return fallback;
    }

    return !FALSE_WORDS.has(String(value).toLowerCase());
}

function list(value) {
    return String(value).split(/[\s,]+/).filter(Boolean);
}

/**
 * 規格 = JSON 規格 + 離散屬性覆寫。dataset 傳入 element.dataset 或同形物件。
 */
export function parseSpec(dataset) {
    let spec = {};

    if (dataset.chart) {
        try {
            const parsed = JSON.parse(dataset.chart);

            if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
                spec = parsed;
            }
        } catch (error) {
            throw new Error('chart：data-chart 不是合法 JSON（' + error.message + '）');
        }
    }

    if (dataset.chartType) spec.type = dataset.chartType;
    if (dataset.chartCursor) spec.cursor = dataset.chartCursor;
    if (dataset.chartTheme) spec.theme = dataset.chartTheme;
    if (dataset.chartHook) spec.hook = dataset.chartHook;
    if (dataset.chartDriver) spec.driver = dataset.chartDriver;
    if (dataset.chartSync) spec.sync = dataset.chartSync;
    if (dataset.chartSource) spec.source = dataset.chartSource;
    if (dataset.chartLocale) spec.locale = dataset.chartLocale;

    if (dataset.chartRefresh !== undefined) {
        spec.refresh = Number.parseFloat(dataset.chartRefresh) || 0;
    }

    // amCharts 原生 UI 的離散屬性：各自獨立，寫進 driverOptions.amcharts，不污染通用規格
    const amcharts = {};

    if (dataset.chartZoomOutButton !== undefined) {
        amcharts.zoomOutButton = truthy(dataset.chartZoomOutButton, true);
    }

    if (dataset.chartAxisTooltips !== undefined) {
        const axes = list(dataset.chartAxisTooltips).map((item) => item.toLowerCase());

        amcharts.xAxisTooltip = axes.includes('x') || axes.includes('xy');
        amcharts.yAxisTooltip = axes.includes('y') || axes.includes('xy');
    }

    if (dataset.chartRenderer !== undefined) {
        amcharts.renderer = String(dataset.chartRenderer).toLowerCase() === 'canvas' ? 'canvas' : 'svg';
    }

    if (Object.keys(amcharts).length) {
        spec.driverOptions = { ...(spec.driverOptions || {}) };
        spec.driverOptions.amcharts = { ...(spec.driverOptions.amcharts || {}), ...amcharts };
    }

    if (dataset.chartEmptyCursor !== undefined) {
        spec.emptyCursor = truthy(dataset.chartEmptyCursor, false);
    }

    if (dataset.chartLegend !== undefined) {
        spec.legend = truthy(dataset.chartLegend, true);
    }

    if (dataset.chartLegendValues !== undefined) {
        spec.legendValues = truthy(dataset.chartLegendValues, false);
    }

    if (dataset.chartZoom !== undefined) {
        const axes = list(dataset.chartZoom);
        const off = axes.length === 1 && FALSE_WORDS.has(axes[0].toLowerCase());

        spec.zoom = {
            ...(spec.zoom || {}),
            x: !off && (axes.includes('x') || axes.includes('xy') || axes.includes('true')),
            y: !off && (axes.includes('y') || axes.includes('xy')),
            wheel: !off && axes.includes('wheel'),
        };
    }

    return normalizeSpec(spec);
}

export function normalizeSpec(input) {
    const spec = { ...input };

    spec.type = TYPES.includes(spec.type) ? spec.type : 'line';
    spec.cursor = CURSORS.includes(spec.cursor) ? spec.cursor : 'cross';
    spec.series = Array.isArray(spec.series) ? spec.series : [];
    spec.zoom = { x: true, y: false, mode: 'select', wheel: false, ...(spec.zoom || {}) };
    spec.legend = spec.legend !== false;
    spec.legendValues = spec.legend && spec.legendValues === true;
    spec.emptyCursor = spec.emptyCursor === true;
    spec.driver = typeof spec.driver === 'string' && spec.driver ? spec.driver : '';
    spec.driverOptions = spec.driverOptions && typeof spec.driverOptions === 'object' && !Array.isArray(spec.driverOptions)
        ? spec.driverOptions : {};
    spec.refresh = Number.isFinite(spec.refresh) && spec.refresh > 0 ? spec.refresh : 0;
    spec.theme = spec.theme || 'animated';
    spec.export = spec.export && typeof spec.export === 'object' ? spec.export : null;

    if (spec.export) {
        spec.export = {
            ...spec.export,
            formats: (spec.export.formats || []).filter((format) => EXPORT_FORMATS.includes(format)),
        };
    }

    spec.marks = (Array.isArray(spec.marks) ? spec.marks : []).filter((mark) => mark
        && MARK_KINDS.includes(mark.kind));

    if (spec.time) {
        spec.time = {
            unit: TIME_UNITS.includes(spec.time.unit) ? spec.time.unit : 'day',
            count: Math.max(1, Number.parseInt(spec.time.count, 10) || 1),
            ranges: (spec.time.ranges || []).filter((range) => RANGE_PRESETS.includes(range)),
            granularity: (spec.time.granularity || []).filter((unit) => TIME_UNITS.includes(unit)),
        };
    }

    return spec;
}

/* 空資料 --------------------------------------------------------------- */

/**
 * 是否有「可畫的資料」：至少一列、而且至少一個序列有有限數值。
 * 全是 null／空字串的列也算沒有資料，避免畫出一張空白座標軸。
 */
export function hasData(rows, spec) {
    if (!Array.isArray(rows) || rows.length === 0) {
        return false;
    }

    const keys = (spec?.series || []).map((series) => series.key);

    if (keys.length === 0) {
        return true;
    }

    return rows.some((row) => row && keys.some((key) => {
        const value = row[key];

        return value !== null && value !== undefined && value !== '' && Number.isFinite(Number(value));
    }));
}

/* 時間範圍 ------------------------------------------------------------- */

const DAY = 86400000;

/**
 * 預設範圍 → [start, end] 毫秒。以資料最後一點為「現在」，
 * 這樣歷史資料集也能用 1M／3M 按鈕。all 回傳 null 代表完整範圍。
 */
export function presetBounds(preset, min, max) {
    if (!Number.isFinite(min) || !Number.isFinite(max) || max < min) {
        return null;
    }

    const spans = { '1D': DAY, '1W': 7 * DAY, '1M': 30 * DAY, '3M': 91 * DAY, '6M': 182 * DAY, '1Y': 365 * DAY };

    if (preset === 'all') {
        return [min, max];
    }

    if (preset === 'YTD') {
        const start = Date.UTC(new Date(max).getUTCFullYear(), 0, 1);

        return [Math.max(min, start), max];
    }

    if (spans[preset] === undefined) {
        return null;
    }

    return [Math.max(min, max - spans[preset]), max];
}

/** 0..1 的 start/end 夾在合法範圍，且至少留一個極小區間。 */
export function clampRange(start, end) {
    let s = Number(start);
    let e = Number(end);

    if (!Number.isFinite(s) || !Number.isFinite(e)) {
        return null;
    }

    s = Math.min(1, Math.max(0, s));
    e = Math.min(1, Math.max(0, e));

    if (e < s) {
        [s, e] = [e, s];
    }

    return { start: s, end: Math.max(e, Math.min(1, s + 0.0001)) };
}

export function sameRange(a, b, epsilon = 0.0005) {
    return !!a && !!b
        && Math.abs(a.start - b.start) < epsilon
        && Math.abs(a.end - b.end) < epsilon;
}

/* 標籤避讓 ------------------------------------------------------------- */

/**
 * 資料標籤過密時減少顯示。
 *
 * items: [{x, y, priority?}]（全域像素座標）。回傳每個索引是否顯示。
 * 優先序高的先佔位（預設為極值：離平均最遠者優先），之後與已佔位點
 * 在 minGap 內重疊的就隱藏。O(n log n)，只比較同一欄附近的點。
 */
export function declutter(items, minGap = 36) {
    const visible = new Array(items.length).fill(false);
    const order = items
        .map((item, index) => ({ index, priority: item.priority ?? 0 }))
        .sort((a, b) => b.priority - a.priority || a.index - b.index);
    const kept = [];

    order.forEach(({ index }) => {
        const item = items[index];

        if (!Number.isFinite(item.x) || !Number.isFinite(item.y)) {
            return;
        }

        const collides = kept.some((other) => Math.abs(other.x - item.x) < minGap
            && Math.abs(other.y - item.y) < minGap / 2);

        if (!collides) {
            visible[index] = true;
            kept.push(item);
        }
    });

    return visible;
}

/* 原生 amCharts 設定 -------------------------------------------------- */

/**
 * rawConfig／amchart 設定可寫 JsonParser 的記法：
 *   {"type":"Color","value":"#ff0000"}  → am5.color
 *   {"type":"Percent","value":50}       → am5.percent
 * 不認得的物件保持原樣（plain value）。
 */
export function revive(value, factory) {
    if (Array.isArray(value)) {
        return value.map((item) => revive(item, factory));
    }

    if (value && typeof value === 'object') {
        if (value.type === 'Color' && 'value' in value) {
            return factory.color(value.value);
        }

        if (value.type === 'Percent' && 'value' in value) {
            return factory.percent(value.value);
        }

        return Object.fromEntries(
            Object.entries(value).map(([key, item]) => [key, revive(item, factory)]),
        );
    }

    return value;
}

/** 防止 `__proto__` 之類的 key 污染原型。 */
export function safeKeys(object) {
    return Object.keys(object || {}).filter((key) => !['__proto__', 'constructor', 'prototype'].includes(key));
}

export function mergeSettings(target, source) {
    safeKeys(source).forEach((key) => {
        const next = source[key];

        if (next && typeof next === 'object' && !Array.isArray(next)
            && target[key] && typeof target[key] === 'object' && !Array.isArray(target[key])) {
            mergeSettings(target[key], next);
        } else {
            target[key] = next;
        }
    });

    return target;
}

/**
 * 伺服器回應 → 資料列。支援 {rows}、{chart:{rows}}、或直接陣列，
 * 這樣 Linker 方法回 ok(['rows' => …]) 或 ok(['chart' => …]) 都可以。
 */
export function extractPayload(data, key = 'chart') {
    if (Array.isArray(data)) {
        return { rows: data };
    }

    if (!data || typeof data !== 'object') {
        return {};
    }

    const scoped = data[key];

    if (Array.isArray(scoped)) {
        return { rows: scoped };
    }

    const source = scoped && typeof scoped === 'object' ? scoped : data;

    return {
        rows: Array.isArray(source.rows) ? source.rows : undefined,
        append: Array.isArray(source.append) ? source.append : undefined,
        zoom: source.zoom && typeof source.zoom === 'object' ? source.zoom : undefined,
        tasks: source.tasks && typeof source.tasks === 'object' ? source.tasks : undefined,
    };
}

/** 滾動視窗：保留最後 limit 筆。 */
export function appendRows(rows, extra, limit = 0) {
    const merged = rows.concat(extra);

    return limit > 0 && merged.length > limit ? merged.slice(merged.length - limit) : merged;
}
