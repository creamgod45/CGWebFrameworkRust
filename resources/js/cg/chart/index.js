import { callLinker } from '../linker.js';
import {
    adaptController, chartDriver, chartDrivers, defaultChartDriver, negotiate, registerChartDriver,
    setDefaultChartDriver, unregisterChartDriver, waitForChartDriver,
} from './driver.js';
import { registerBuiltinDrivers } from './drivers/index.js';
import {
    appendRows, clampRange, extractPayload, parseSpec, sameRange,
} from './spec.js';

/**
 * Chart 綁定層。
 *
 * 只讀 [data-chart] 屬性（規格見 ./spec.js），所以：
 *   - renderBlade 插入的片段：cg:rendered 會再掃一次
 *   - @linker 掛載（Stateful／Stateless）：資料與同步都走 callLinker()
 *   - 不需要全域變數；擴充用 registerChartHook(name, fn)
 *
 * 繪圖由「驅動」負責（見 ./driver.js 的標準介面）：預設 amCharts，
 * data-chart-driver／PHP ->driver() 可換成 chartjs 或任何用 registerChartDriver()
 * 註冊的驅動。驅動本體在圖表第一次進入視窗時才動態載入。
 */

registerBuiltinDrivers();

export {
    chartDriver, chartDrivers, defaultChartDriver, registerChartDriver, setDefaultChartDriver, unregisterChartDriver,
    waitForChartDriver,
};

const instances = new Map();
const hooks = new Map();
const groups = new Map();
const pageId = Math.random().toString(36).slice(2);

/** 註冊命名擴充；PHP ->hook('name') 只能引用名稱，伺服器不能送程式碼。 */
export function registerChartHook(name, fn) {
    hooks.set(name, fn);
}

/* 同步 ----------------------------------------------------------------- */

function groupOf(name) {
    let group = groups.get(name);

    if (!group) {
        const channel = typeof BroadcastChannel === 'function' ? new BroadcastChannel('cg-chart:' + name) : null;

        group = { members: new Set(), channel };
        groups.set(name, group);

        channel?.addEventListener('message', (event) => {
            const data = event.data || {};

            if (data.page === pageId) return;

            group.members.forEach((member) => member.controller?.applyRange(data.range));
        });
    }

    return group;
}

function publish(entry, range) {
    const name = entry.spec.sync;

    if (!name) return;

    const group = groupOf(name);

    group.members.forEach((member) => {
        if (member !== entry) member.controller?.applyRange(range);
    });
    group.channel?.postMessage({ page: pageId, range });

    if (entry.spec.syncCall) {
        clearTimeout(entry.syncTimer);
        entry.syncTimer = setTimeout(() => {
            callLinker(entry.element, entry.spec.syncCall, { group: name, start: range.start, end: range.end })
                .catch(() => null);
        }, 600);
    }
}

/* 資料 ----------------------------------------------------------------- */

function readRows(element) {
    const script = element.querySelector(':scope > [data-chart-data]');

    if (!script) return [];

    try {
        const rows = JSON.parse(script.textContent || '[]');

        return Array.isArray(rows) ? rows : [];
    } catch {
        return [];
    }
}

function sourceArgs(element) {
    try {
        return JSON.parse(element.dataset.chartSourceArgs || '{}') || {};
    } catch {
        return {};
    }
}

function status(element, message) {
    const node = element.querySelector('[data-chart-status]');

    if (!node) return;

    node.textContent = message || '';
    node.hidden = !message;
}

/**
 * 「無資料」提示：[data-chart-empty] 在沒有可畫資料時顯示。
 * 有 source 的圖表在第一次載入完成前不顯示，避免先閃一下「無資料」。
 */
function syncEmpty(entry) {
    const node = entry.element.querySelector('[data-chart-empty]');

    if (!node || !entry.controller) return;

    const waiting = entry.spec.source && !entry.pulled;

    node.hidden = waiting || entry.controller.hasData();
}

async function pull(entry) {
    const { element, spec } = entry;

    if (!spec.source || !element.isConnected) return;

    const payload = await callLinker(element, spec.source, sourceArgs(element));

    entry.pulled = true;

    if (!payload || payload.ok === false) {
        syncEmpty(entry);

        return;
    }

    const data = extractPayload(payload.data, spec.dataKey || 'chart');
    const controller = entry.controller;

    if (!controller) return;

    if (data.rows) controller.setRows(data.rows);
    if (data.append) controller.appendRows(data.append, spec.window || 0);

    if (data.zoom) {
        const next = clampRange(data.zoom.start, data.zoom.end);

        if (next && !sameRange(next, controller.range())) controller.applyRange(next);
    }

    syncEmpty(entry);
}

/* 工具列 --------------------------------------------------------------- */

function wireToolbar(entry) {
    const { element } = entry;

    element.addEventListener('click', (event) => {
        const target = event.target instanceof Element ? event.target : null;

        if (!target || !element.contains(target)) return;

        const range = target.closest('[data-chart-range]');
        const reset = target.closest('[data-chart-reset]');
        const reload = target.closest('[data-chart-reload]');
        const download = target.closest('[data-chart-export]');

        if (range && entry.controller) {
            // 最終範圍由 engine 的 start/end 事件發佈，不在這裡先發一次舊值
            entry.controller.preset(range.dataset.chartRange);
        } else if (reset && entry.controller) {
            entry.controller.resetZoom();
        } else if (reload) {
            pull(entry);
        } else if (download && entry.controller) {
            download.closest('details')?.removeAttribute('open');
            entry.controller.exportAs(download.dataset.chartExport).catch((error) => {
                status(element, 'Export failed: ' + error.message);
            });
        }
    });

    element.querySelector('[data-chart-granularity]')?.addEventListener('change', (event) => {
        entry.controller?.granularity(event.target.value);
    });
}

function startRefresh(entry) {
    const seconds = entry.spec.refresh;

    if (!seconds || !entry.spec.source) return;

    entry.timer = setInterval(() => {
        if (!entry.element.isConnected) {
            dispose(entry);

            return;
        }

        if (document.hidden) return;

        pull(entry);
    }, seconds * 1000);
}

/* 生命週期 ------------------------------------------------------------- */

function dispose(entry) {
    clearInterval(entry.timer);
    clearTimeout(entry.syncTimer);
    entry.observer?.disconnect();
    entry.controller?.dispose();

    if (entry.spec.sync) groups.get(entry.spec.sync)?.members.delete(entry);

    instances.delete(entry.element);
}

function sweep() {
    instances.forEach((entry) => {
        if (!entry.element.isConnected) dispose(entry);
    });
}

async function start(entry) {
    const { element } = entry;

    try {
        // 驅動可能由較晚載入的模組註冊：等它，而不是立刻失敗
        const driver = await waitForChartDriver(entry.spec.driver);
        const plan = negotiate(entry.spec, driver.capabilities, driver.name);
        const spec = plan.spec;

        // 不支援的圖表類型降級沒有意義：顯示訊息，不畫一張錯的圖
        if (plan.fatal) {
            const message = 'Driver "' + driver.name + '" does not support ' + plan.fatal.replace('type:', 'chart type ');

            console.warn('chart：' + message, element);
            status(element, message);

            return;
        }

        if (plan.missing.length) {
            console.warn('chart：驅動 [' + driver.name + '] 不支援 ' + plan.missing.join('、') + '，已降級', element);
        }

        entry.spec = plan.spec;
        entry.driver = driver.name;

        const { mount } = await driver.load();

        if (!element.isConnected) {
            instances.delete(element);

            return;
        }

        const raw = await mount(element, plan.spec, entry.rows, {
            hook: spec.hook ? hooks.get(spec.hook) : null,
            onRange: (range) => publish(entry, range),
            options: (plan.spec.driverOptions && plan.spec.driverOptions[driver.name]) || {},
            warn: (message) => console.warn('chart[' + driver.name + ']：' + message, element),
        });

        entry.controller = adaptController(raw, driver.name, entry.rows);
        element.dataset.chartDriver = driver.name;
        element.dataset.chartReady = 'true';
        syncEmpty(entry);

        if (spec.hook && !hooks.has(spec.hook)) {
            console.warn('chart：找不到 hook [' + spec.hook + ']，請先 registerChartHook()', element);
        }

        if (spec.sync) groupOf(spec.sync).members.add(entry);

        startRefresh(entry);

        // 沒有內嵌資料但有 source：第一次載入走 Linker
        if (!entry.rows.length && spec.source && spec.type !== 'gantt') pull(entry);
    } catch (error) {
        console.error('chart：初始化失敗', error, element);
        status(element, 'Chart failed: ' + error.message);
    }
}

function wire(element) {
    if (instances.has(element)) return;

    let spec;

    try {
        spec = parseSpec(element.dataset);
    } catch (error) {
        console.error(error, element);
        status(element, error.message);

        return;
    }

    const entry = {
        element, spec, rows: readRows(element), controller: null, timer: null, syncTimer: null, observer: null,
    };

    instances.set(element, entry);
    wireToolbar(entry);

    if (typeof IntersectionObserver !== 'function') {
        start(entry);

        return;
    }

    entry.observer = new IntersectionObserver((records) => {
        if (records.some((record) => record.isIntersecting)) {
            entry.observer.disconnect();
            entry.observer = null;
            start(entry);
        }
    }, { rootMargin: '200px' });
    entry.observer.observe(element);
}

export function bindCharts(root = document) {
    if (!root || !root.querySelectorAll) return;

    sweep();
    root.querySelectorAll('[data-chart]').forEach(wire);
}

document.addEventListener('cg:rendered', (event) => bindCharts(event.detail?.root || document));

export default bindCharts;
