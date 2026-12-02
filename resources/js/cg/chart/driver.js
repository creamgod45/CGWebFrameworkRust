/**
 * Chart 驅動標準介面（純函式 + 註冊表，不依賴 DOM，可直接用 node --test）。
 *
 * 分三層：
 *
 *   規格 (spec.js)      中立的圖表描述：type、series、axes、cursor、zoom、sync、export…
 *   綁定 (index.js)     Linker、同步群組、工具列、資料更新——只認識 controller，不認識任何圖表庫
 *   驅動 (drivers/*)    把中立規格畫成實際圖表的轉接層（amCharts、Chart.js、你自己的…）
 *
 * 驅動 = 描述檔（ChartDriverDescriptor）+ 一個 mount()：
 *
 *   registerChartDriver({                                  // 任何時間、任何模組；同名會丟例外，
 *       name: 'echarts',                                     // 覆蓋請傳第二個參數 { replace: true }
 *       capabilities: ['type:line', 'type:column', 'zoom', 'export:png'],  // 或 manifest
 *       load: () => import('./my-echarts-driver.js'),                      // 模組要輸出 mount()
 *   });
 *
 *   mount(element, spec, rows, ctx) → Promise<ChartController>
 *
 *   ctx.hook          registerChartHook 註冊的函式（可為 null）
 *   ctx.onRange(r)    使用者縮放後呼叫，{ start, end }，值域 0..1
 *   ctx.options       spec.driverOptions[driver.name]，驅動專屬設定
 *   ctx.warn(message) 回報「不支援／已降級」的訊息（開發模式會進 console）
 *
 * ChartController（mount 的回傳值）：
 *
 *   必要   range()  applyRange({start,end})  setRows(rows)  hasData()  dispose()
 *   選用   appendRows(rows, limit)  preset(name)  resetZoom()  granularity(unit)  exportAs(format)
 *          缺的選用方法會由 adaptController() 補上安全的預設行為，不會丟例外。
 *
 * 能力（capabilities）是字串清單；規格需要什麼由 requiredCapabilities() 推導，
 * 驅動沒宣告的能力由 negotiate() 安全降級，並回報 missing。
 */

import { appendRows as mergeRows } from './spec.js';

export const XY_TYPES = ['line', 'area', 'step', 'column', 'bar', 'scatter'];
export const CONTROLLER_REQUIRED = ['range', 'applyRange', 'setRows', 'hasData', 'dispose'];
export const CONTROLLER_OPTIONAL = ['appendRows', 'preset', 'resetZoom', 'granularity', 'exportAs'];

/** 所有合法能力名稱；驅動宣告了清單以外的名稱會被契約測試擋下（避免拼字錯誤）。 */
export const KNOWN_CAPABILITIES = new Set([
    ...['line', 'area', 'step', 'column', 'bar', 'scatter', 'pie', 'donut', 'gantt', 'raw'].map((type) => 'type:' + type),
    'zoom', 'pan', 'sync', 'axes:y2', 'cursor', 'cursor:multi', 'scrollbar', 'date-axis', 'granularity',
    'marks', 'labels', 'stacked', 'legend', 'legend:values', 'theme', 'palette', 'native', 'hook',
    ...['png', 'jpg', 'svg', 'pdf', 'csv', 'json', 'xlsx', 'print', 'html'].map((format) => 'export:' + format),
]);

/* 能力推導與降級 ------------------------------------------------------- */

/**
 * 規格需要哪些能力。PHP 的 ChartCapabilities::required() 與這裡必須一致，
 * 兩邊都用 tests/Fixtures/chart-capabilities.json 驗證。
 */
export function requiredCapabilities(spec, driverName = '') {
    const type = spec.type || 'line';
    const need = new Set(['type:' + type]);
    const xy = XY_TYPES.includes(type);
    const series = Array.isArray(spec.series) ? spec.series : [];
    const options = (spec.driverOptions && spec.driverOptions[driverName]) || {};

    if (xy) {
        if (spec.zoom && (spec.zoom.x || spec.zoom.y)) need.add('zoom');
        if (spec.zoom && spec.zoom.mode === 'pan' && (spec.zoom.x || spec.zoom.y)) need.add('pan');
        if (series.some((item) => item.axis === 2)) need.add('axes:y2');
        if (spec.cursor && spec.cursor !== 'none') need.add('cursor');
        if (spec.cursor === 'multi' || spec.cursor === 'segment') need.add('cursor:multi');
        if (spec.scrollbar) need.add('scrollbar');
        if (spec.dateField) need.add('date-axis');
        if (spec.time && Array.isArray(spec.time.granularity) && spec.time.granularity.length) need.add('granularity');
        if (Array.isArray(spec.marks) && spec.marks.length) need.add('marks');
        if (series.some((item) => item.stacked)) need.add('stacked');
        if (spec.legendValues && spec.legend !== false) need.add('legend:values');
    }

    if (spec.sync) need.add('sync');
    if (series.some((item) => item.labels)) need.add('labels');
    if (spec.legend !== false && type !== 'gantt' && type !== 'raw') need.add('legend');
    if (spec.palette && spec.palette.length) need.add('palette');
    if (spec.hook) need.add('hook');
    if (type === 'raw' || options.merge) need.add('native');

    ((spec.export && spec.export.formats) || []).forEach((format) => need.add('export:' + format));

    return [...need].sort();
}

/**
 * 依驅動能力把規格降到「畫得出來」的程度。不丟例外；回傳
 *   { spec, missing, fatal }
 * fatal＝圖表類型本身不支援（降級沒有意義，呼叫端應該顯示訊息而不是畫錯的圖）。
 */
export function negotiate(spec, capabilities, driverName = '') {
    const has = capabilities instanceof Set ? capabilities : new Set(capabilities);
    const missing = requiredCapabilities(spec, driverName).filter((name) => !has.has(name));
    const next = structuredClone(spec);
    const lacks = (name) => missing.includes(name);

    if (lacks('type:' + next.type)) {
        return { spec: next, missing, fatal: 'type:' + next.type };
    }

    if (lacks('zoom') && next.zoom) next.zoom = { ...next.zoom, x: false, y: false };
    if (lacks('pan') && next.zoom) next.zoom = { ...next.zoom, mode: 'select' };
    if (lacks('sync')) delete next.sync;

    if (lacks('axes:y2')) {
        next.series.forEach((item) => { if (item.axis === 2) item.axis = 1; });
        if (next.axes) delete next.axes.y2;
    }

    if (lacks('cursor')) next.cursor = 'none';
    else if (lacks('cursor:multi')) next.cursor = 'cross';

    if (lacks('scrollbar')) delete next.scrollbar;
    if (lacks('granularity') && next.time) next.time.granularity = [];
    if (lacks('marks')) next.marks = [];
    if (lacks('labels')) next.series.forEach((item) => { delete item.labels; });
    if (lacks('stacked')) next.series.forEach((item) => { delete item.stacked; });
    if (lacks('hook')) delete next.hook;
    if (lacks('palette')) delete next.palette;
    if (lacks('legend')) next.legend = false;
    if (lacks('legend:values') || !next.legend) delete next.legendValues;

    if (next.export) {
        next.export.formats = next.export.formats.filter((format) => !lacks('export:' + format));

        if (!next.export.formats.length) next.export = null;
    }

    if (lacks('native') && next.driverOptions && next.driverOptions[driverName]) {
        delete next.driverOptions[driverName].merge;
    }

    return { spec: next, missing, fatal: null };
}

/* 註冊表 --------------------------------------------------------------- */

const registry = new Map();
const waiters = new Map();
let defaultName = 'amcharts';

/** 圖表啟動時等驅動註冊的上限；驅動可以在任何時間、任何模組註冊，不必搶在圖表之前。 */
export const DRIVER_WAIT_MS = 3000;

/** 驅動描述檔的結構檢查；回傳錯誤字串清單（空＝合格）。 */
export function validateDescriptor(descriptor) {
    const errors = [];

    if (!descriptor || typeof descriptor !== 'object') return ['描述檔必須是物件'];

    if (typeof descriptor.name !== 'string' || !/^[a-z][a-z0-9-]*$/.test(descriptor.name)) {
        errors.push('name 必須是小寫字母、數字與連字號（例如 "echarts"）');
    }

    if (!Array.isArray(descriptor.capabilities) || descriptor.capabilities.length === 0) {
        errors.push('capabilities 必須是非空陣列');
    } else {
        descriptor.capabilities.forEach((name) => {
            if (!KNOWN_CAPABILITIES.has(name)) errors.push('未知的能力 "' + name + '"');
        });

        if (!descriptor.capabilities.some((name) => name.startsWith('type:'))) {
            errors.push('至少要支援一種圖表類型（type:*）');
        }
    }

    if (typeof descriptor.load !== 'function') errors.push('load 必須是回傳模組的函式（() => import(...)）');

    return errors;
}

/**
 * 註冊驅動。同名已註冊時丟例外（不會被默默覆蓋）；要覆蓋請傳 { replace: true }。
 * 重複註冊「同一個」描述檔物件不算衝突（模組被載入兩次時不會出錯）。
 */
export function registerChartDriver(descriptor, { replace = false } = {}) {
    const errors = validateDescriptor(descriptor);

    if (errors.length) {
        throw new Error('chart：驅動 [' + (descriptor && descriptor.name) + '] 不合格：' + errors.join('；'));
    }

    const existing = registry.get(descriptor.name);

    if (existing && !replace) {
        if (existing.source === descriptor) return existing;

        throw new Error('chart：驅動 [' + descriptor.name + '] 已註冊；要覆蓋請用 registerChartDriver(descriptor, { replace: true })');
    }

    const frozen = Object.freeze({
        ...descriptor,
        capabilities: Object.freeze([...descriptor.capabilities]),
        source: descriptor,
    });

    registry.set(descriptor.name, frozen);
    waiters.get(descriptor.name)?.forEach((resolve) => resolve(frozen));
    waiters.delete(descriptor.name);

    return frozen;
}

/**
 * 等驅動註冊完成（已註冊就立刻回傳）。超過 timeout 仍沒有就以與 resolveDriver() 相同的訊息 reject。
 */
export function waitForChartDriver(name, timeout = DRIVER_WAIT_MS) {
    const target = name || defaultName;

    if (registry.has(target)) return Promise.resolve(registry.get(target));

    return new Promise((resolve, reject) => {
        const list = waiters.get(target) || [];
        const timer = setTimeout(() => {
            const remaining = (waiters.get(target) || []).filter((item) => item !== done);

            if (remaining.length) waiters.set(target, remaining);
            else waiters.delete(target);

            try {
                resolveDriver({ driver: target });
            } catch (error) {
                reject(error);
            }
        }, timeout);
        const done = (driver) => {
            clearTimeout(timer);
            resolve(driver);
        };

        list.push(done);
        waiters.set(target, list);
    });
}

export function unregisterChartDriver(name) {
    registry.delete(name);
}

export function chartDriver(name) {
    return registry.get(name) || null;
}

export function chartDrivers() {
    return [...registry.values()];
}

export function setDefaultChartDriver(name) {
    defaultName = name;
}

export function defaultChartDriver() {
    return defaultName;
}

/** 依規格選驅動；找不到時錯誤訊息直接列出已註冊的名稱。 */
export function resolveDriver(spec) {
    const name = spec.driver || defaultName;
    const driver = registry.get(name);

    if (!driver) {
        const known = [...registry.keys()].join('、') || '（沒有任何驅動）';

        throw new Error('chart：找不到驅動 [' + name + ']，已註冊：' + known + '。請先 registerChartDriver()');
    }

    return driver;
}

/* Controller ----------------------------------------------------------- */

/**
 * 檢查並補齊 controller。缺必要方法 → 丟出說明清楚的錯誤；缺選用方法 → 安全預設。
 */
export function adaptController(raw, driverName, initialRows = []) {
    if (!raw || typeof raw !== 'object') {
        throw new Error('chart：驅動 [' + driverName + '] 的 mount() 必須回傳 controller 物件');
    }

    const missing = CONTROLLER_REQUIRED.filter((method) => typeof raw[method] !== 'function');

    if (missing.length) {
        throw new Error('chart：驅動 [' + driverName + '] 的 controller 缺少必要方法：' + missing.join('、'));
    }

    let rows = Array.isArray(initialRows) ? initialRows : [];
    const controller = raw;
    const setRows = raw.setRows.bind(raw);

    controller.setRows = (next) => {
        rows = Array.isArray(next) ? next : [];

        return setRows(rows);
    };

    controller.appendRows = typeof raw.appendRows === 'function'
        ? raw.appendRows.bind(raw)
        : (extra, limit = 0) => controller.setRows(mergeRows(rows, extra, limit));

    controller.preset = typeof raw.preset === 'function' ? raw.preset.bind(raw) : () => false;
    controller.resetZoom = typeof raw.resetZoom === 'function' ? raw.resetZoom.bind(raw) : () => {};
    controller.granularity = typeof raw.granularity === 'function' ? raw.granularity.bind(raw) : () => {};
    controller.exportAs = typeof raw.exportAs === 'function'
        ? raw.exportAs.bind(raw)
        : async (format) => { throw new Error('驅動 [' + driverName + '] 不支援匯出 ' + format); };

    return controller;
}
