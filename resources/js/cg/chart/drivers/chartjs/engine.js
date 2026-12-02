/**
 * Chart.js 驅動。
 *
 * 這是「第二個驅動」的參考實作：只用標準介面（driver.js），
 * 不碰 index.js 的任何內部。想寫自己的驅動時，複製這個檔案改就好。
 */

import {
    ArcElement, BarController, BarElement, CategoryScale, Chart, DoughnutController, Filler, Legend,
    LineController, LineElement, LinearScale, PointElement, ScatterController, TimeScale, Tooltip,
} from 'chart.js';
import 'chartjs-adapter-date-fns';
import zoomPlugin from 'chartjs-plugin-zoom';
import { clampRange, mergeSettings, presetBounds, sameRange } from '../../spec.js';
import { formatNumber, renderTooltip } from '../shared/format.js';

Chart.register(
    ArcElement, BarController, BarElement, CategoryScale, DoughnutController, Filler, Legend, LineController,
    LineElement, LinearScale, PointElement, ScatterController, TimeScale, Tooltip, zoomPlugin,
);

const PALETTE = ['#2563eb', '#16a34a', '#d97706', '#dc2626', '#7c3aed', '#0891b2', '#db2777', '#65a30d'];

const isPie = (spec) => spec.type === 'pie' || spec.type === 'donut';
const colorAt = (spec, index) => (spec.palette && spec.palette.length ? spec.palette : PALETTE)[index % (spec.palette?.length || PALETTE.length)];

function datasetFor(spec, item, index) {
    const type = item.type || spec.type;
    const bar = type === 'column' || type === 'bar';
    const color = item.color || colorAt(spec, index);
    const base = {
        label: item.name,
        parsing: { xAxisKey: spec.dateField || spec.categoryField, yAxisKey: item.key },
        borderColor: color,
        backgroundColor: bar ? color : color + '33',
        yAxisID: item.axis === 2 ? 'y2' : 'y1',
        hidden: item.visible === false,
        borderWidth: item.width || 2,
        borderDash: item.dashed ? [6, 4] : undefined,
        stack: item.stacked ? 'stack' : undefined,
        tension: item.smooth ? 0.35 : 0,
        pointRadius: type === 'scatter' ? 4 : 2,
        showLine: type !== 'scatter',
    };

    if (bar) return { ...base, type: 'bar' };

    return {
        ...base,
        type: 'line',
        fill: type === 'area' ? 'origin' : false,
        stepped: type === 'step' ? 'middle' : false,
    };
}

function buildConfig(spec, rows, options) {
    if (isPie(spec)) {
        const first = spec.series[0];

        return {
            type: 'doughnut',
            data: {
                labels: rows.map((row) => row[spec.categoryField]),
                datasets: [{
                    data: rows.map((row) => Number(row[first.key])),
                    backgroundColor: rows.map((_, index) => colorAt(spec, index)),
                }],
            },
            options: {
                responsive: true,
                maintainAspectRatio: false,
                cutout: spec.type === 'pie' ? 0 : '55%',
                plugins: { legend: { display: spec.legend !== false } },
            },
        };
    }

    const horizontal = spec.type === 'bar';
    const time = Boolean(spec.dateField);
    const stacked = spec.series.some((item) => item.stacked);
    const useSecond = spec.series.some((item) => item.axis === 2);
    const hasBar = spec.series.some((item) => ['column', 'bar'].includes(item.type || spec.type));
    const axes = spec.axes || {};

    const valueScale = (id, position) => ({
        type: 'linear',
        position,
        stacked,
        min: axes[id]?.min,
        max: axes[id]?.max,
        beginAtZero: hasBar,
        title: { display: Boolean(axes[id]?.title), text: axes[id]?.title },
        ticks: { callback: (value) => formatNumber(axes[id]?.format || spec.numberFormat || '#,###.##', value) },
        grid: { drawOnChartArea: id === 'y1' },
    });

    const zoomOn = spec.zoom && (spec.zoom.x || spec.zoom.y);

    return {
        type: hasBar ? 'bar' : 'line',
        data: {
            // 類別軸一定要明確給 labels：否則 min／max 會被當成「新標籤」塞進去，縮放就壞了
            labels: time ? undefined : rows.map((row) => row[spec.categoryField]),
            datasets: spec.series.map((item, index) => datasetFor(spec, item, index)),
        },
        options: {
            responsive: true,
            maintainAspectRatio: false,
            animation: { duration: 400 },
            indexAxis: horizontal ? 'y' : 'x',
            interaction: { mode: spec.cursor === 'none' ? 'nearest' : 'index', intersect: false },
            scales: {
                x: time
                    ? { type: 'time', stacked }
                    : { type: 'category', stacked, offset: hasBar },
                y1: valueScale('y1', 'left'),
                ...(useSecond ? { y2: valueScale('y2', 'right') } : {}),
            },
            plugins: {
                legend: { display: spec.legend !== false },
                tooltip: {
                    enabled: spec.cursor !== 'none',
                    callbacks: {
                        label(context) {
                            const item = spec.series[context.datasetIndex];
                            const value = formatNumber(spec.numberFormat || '#,###.##', context.parsed[horizontal ? 'x' : 'y']);

                            return item?.tooltip
                                ? renderTooltip(item.tooltip, { name: item.name, value, category: context.label, date: context.label })
                                : item.name + ': ' + value;
                        },
                    },
                },
                zoom: {
                    zoom: {
                        drag: { enabled: zoomOn && spec.zoom.mode !== 'pan' },
                        wheel: { enabled: Boolean(zoomOn && spec.zoom.wheel) },
                        pinch: { enabled: Boolean(zoomOn) },
                        mode: spec.zoom?.y ? 'xy' : 'x',
                        onZoomComplete: options.onZoom,
                    },
                    pan: { enabled: Boolean(zoomOn && spec.zoom.mode === 'pan'), mode: 'x', onPanComplete: options.onZoom },
                },
            },
        },
    };
}

export async function mount(element, spec, rows, ctx = {}) {
    const host = element.querySelector('[data-chart-canvas]');

    if (!host) throw new Error('chart：找不到 [data-chart-canvas]');

    const canvas = document.createElement('canvas');

    host.replaceChildren(canvas);

    let current = rows;
    let known = { start: 0, end: 1 };
    let applying = false;
    let chart = null;

    const bounds = () => {
        if (spec.dateField) {
            const values = current.map((row) => row[spec.dateField]).filter(Number.isFinite);

            return values.length ? [Math.min(...values), Math.max(...values)] : null;
        }

        return current.length > 1 ? [0, current.length - 1] : null;
    };

    const range = () => {
        const limits = bounds();
        const scale = chart?.scales?.x;

        if (!limits || !scale || !spec.zoom || !(spec.zoom.x || spec.zoom.y)) return null;

        const span = limits[1] - limits[0] || 1;

        return clampRange((scale.min - limits[0]) / span, (scale.max - limits[0]) / span);
    };

    const onZoom = () => {
        if (applying) return;

        const value = range();

        if (value && !sameRange(value, known)) {
            known = value;
            ctx.onRange?.(value);
        }
    };

    const config = buildConfig(spec, current, { onZoom });
    const native = ctx.options?.merge;

    if (isPie(spec)) {
        // pie 的資料不走 parsing，下面 setRows 會重算
    } else {
        config.data.datasets.forEach((dataset) => { dataset.data = current; });
    }

    if (native) mergeSettings(config, native);

    chart = new Chart(canvas, config);

    if (ctx.hook) {
        await ctx.hook({ chart, spec, element, canvas, Chart });
    }

    const refill = () => {
        if (isPie(spec)) {
            const first = spec.series[0];

            chart.data.labels = current.map((row) => row[spec.categoryField]);
            chart.data.datasets[0].data = current.map((row) => Number(row[first.key]));
            chart.data.datasets[0].backgroundColor = current.map((_, index) => colorAt(spec, index));
        } else {
            if (!spec.dateField) chart.data.labels = current.map((row) => row[spec.categoryField]);

            chart.data.datasets.forEach((dataset) => { dataset.data = current; });
        }

        chart.update('none');
    };

    const download = (name, type, content) => {
        const link = document.createElement('a');

        link.href = content.startsWith('data:') ? content : URL.createObjectURL(new Blob([content], { type }));
        link.download = name;
        link.click();
    };

    const filename = spec.export?.filename || 'chart';

    return {
        chart,
        range,

        applyRange(next) {
            const limits = bounds();

            if (!limits || !spec.zoom || !(spec.zoom.x || spec.zoom.y)) return;

            const span = limits[1] - limits[0];

            // 類別軸只能落在整數格；時間軸用毫秒，不需取整
            const pick = (value) => (spec.dateField ? value : Math.round(value));
            const min = pick(limits[0] + span * next.start);
            const max = Math.max(pick(limits[0] + span * next.end), min + 1);

            applying = true;
            known = { start: next.start, end: next.end };
            chart.zoomScale('x', { min, max }, 'none');
            applying = false;
        },

        setRows(next) {
            current = next;
            refill();
        },

        hasData: () => current.some((row) => spec.series.some((item) => Number.isFinite(Number(row[item.key])))),

        preset(name) {
            const limits = bounds();

            if (!limits || !spec.dateField) return false;

            const picked = presetBounds(name, limits[0], limits[1]);

            if (!picked) return false;

            const span = limits[1] - limits[0] || 1;

            this.applyRange({ start: (picked[0] - limits[0]) / span, end: (picked[1] - limits[0]) / span });
            onZoom();

            return true;
        },

        resetZoom() {
            chart.resetZoom('none');
            known = { start: 0, end: 1 };
            ctx.onRange?.(known);
        },

        async exportAs(format) {
            if (format === 'png' || format === 'jpg') {
                const mime = format === 'png' ? 'image/png' : 'image/jpeg';
                const flat = document.createElement('canvas');

                flat.width = canvas.width;
                flat.height = canvas.height;

                const paint = flat.getContext('2d');

                paint.fillStyle = '#ffffff';
                paint.fillRect(0, 0, flat.width, flat.height);
                paint.drawImage(canvas, 0, 0);
                download(`${filename}.${format}`, mime, flat.toDataURL(mime));

                return;
            }

            if (format === 'json') return download(`${filename}.json`, 'application/json', JSON.stringify(current));

            if (format === 'csv') {
                const keys = [spec.dateField || spec.categoryField, ...spec.series.map((item) => item.key)].filter(Boolean);
                const lines = current.map((row) => keys.map((key) => JSON.stringify(row[key] ?? '')).join(','));

                return download(`${filename}.csv`, 'text/csv', [keys.join(','), ...lines].join('\n'));
            }

            throw new Error('Chart.js 驅動不支援匯出 ' + format);
        },

        dispose() {
            chart?.destroy();
            chart = null;
        },
    };
}
