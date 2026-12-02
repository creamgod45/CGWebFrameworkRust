/**
 * amCharts 5 引擎：把 spec（resources/js/chart/spec.js 解析的屬性規格）變成圖表。
 *
 * 這支只會被 chart/index.js 動態 import，所以 amCharts 不在主 bundle 裡。
 * 與 DOM 的耦合只有 canvas 與 readout 兩個節點；工具列、同步、重新整理在 index.js。
 */
import * as am5 from '@amcharts/amcharts5';
import * as am5xy from '@amcharts/amcharts5/xy';
import * as am5percent from '@amcharts/amcharts5/percent';
import {
    clampRange, declutter, hasData, mergeSettings, presetBounds, revive, safeKeys, sameRange,
} from '../../spec.js';
import { tolerateCanvasNoise } from './hitTesting.js';

const THEMES = {
    animated: () => import('@amcharts/amcharts5/themes/Animated'),
    dark: () => import('@amcharts/amcharts5/themes/Dark'),
    responsive: () => import('@amcharts/amcharts5/themes/Responsive'),
    micro: () => import('@amcharts/amcharts5/themes/Micro'),
    kelly: () => import('@amcharts/amcharts5/themes/Kelly'),
    moonrise: () => import('@amcharts/amcharts5/themes/Moonrise'),
    spirited: () => import('@amcharts/amcharts5/themes/Spirited'),
    frozen: () => import('@amcharts/amcharts5/themes/Frozen'),
    dataviz: () => import('@amcharts/amcharts5/themes/Dataviz'),
};

const LOCALES = {
    zh_Hant: () => import('@amcharts/amcharts5/locales/zh_Hant'),
    zh_Hans: () => import('@amcharts/amcharts5/locales/zh_Hans'),
};

const factory = {
    color: (value) => am5.Color.fromString(String(value)),
    percent: (value) => am5.percent(Number(value)),
};

function color(value) {
    return value ? factory.color(value) : undefined;
}

/* 主題與樣式 ---------------------------------------------------------- */

async function applyThemes(root, spec) {
    const themes = [];
    const load = THEMES[spec.theme] || THEMES.animated;
    themes.push((await load()).default.new(root));

    const custom = am5.Theme.new(root);
    const style = spec.style || {};

    if (style.fontFamily) custom.rule('Label').set('fontFamily', style.fontFamily);
    if (style.fontSize) custom.rule('Label').set('fontSize', Number(style.fontSize));
    if (style.textColor) custom.rule('Label').set('fill', color(style.textColor));
    if (style.gridColor) {
        custom.rule('Grid').setAll({ stroke: color(style.gridColor), strokeOpacity: 0.6 });
    }
    if (style.tooltipFill) custom.rule('Tooltip').set('getFillFromSprite', false);
    if (style.tooltipFill) custom.rule('RoundedRectangle', ['tooltip', 'background']).set('fill', color(style.tooltipFill));
    if (spec.palette?.length) {
        custom.rule('ColorSet').set('colors', spec.palette.map(color));
    }

    themes.push(custom);
    root.setThemes(themes);

    if (spec.locale && LOCALES[spec.locale]) {
        root.locale = (await LOCALES[spec.locale]()).default;
    }
}

/* XY ----------------------------------------------------------------- */

function seriesKind(spec, series) {
    const type = series.type || spec.type;

    return type === 'bar' ? 'column' : type;
}

function labelBullet(root, spec, series, seriesSpec, horizontal) {
    const labels = seriesSpec.labels;
    const angle = labels.angle || 0;
    const field = horizontal ? 'valueX' : 'valueY';
    const text = labels.format ? `{${field}.formatNumber("${labels.format}")}` : `{${field}}`;
    const column = seriesKind(spec, seriesSpec) === 'column';

    // 每個標籤都要自己的 settings 與 background；共用同一個 sprite 實例會被重新掛到最後一個標籤上
    return () => {
        const base = series.get('fill') || series.get('stroke');
        const settings = {
            text,
            populateText: true,
            fontSize: spec.style?.fontSize ? Number(spec.style.fontSize) - 1 : 11,
            rotation: angle,
            centerX: angle === 0 ? am5.p50 : (angle < 0 ? am5.p100 : 0),
            centerY: am5.p100,
            dy: -6,
            paddingTop: 2,
            paddingBottom: 2,
            paddingLeft: 6,
            paddingRight: 6,
        };

        if (labels.style === 'badge') {
            settings.background = am5.RoundedRectangle.new(root, {
                fill: am5.color(0xffffff), fillOpacity: 0.92, stroke: base, strokeWidth: 1, cornerRadiusTL: 4, cornerRadiusTR: 4, cornerRadiusBL: 4, cornerRadiusBR: 4,
            });
        } else if (labels.style === 'pill') {
            settings.fill = am5.color(0xffffff);
            settings.background = am5.RoundedRectangle.new(root, {
                fill: base, fillOpacity: 0.95, cornerRadiusTL: 12, cornerRadiusTR: 12, cornerRadiusBL: 12, cornerRadiusBR: 12,
            });
        }

        return am5.Bullet.new(root, {
            locationY: column && !horizontal ? 1 : undefined,
            locationX: column && horizontal ? 1 : undefined,
            sprite: am5.Label.new(root, settings),
        });
    };
}

/** 序列數值的顯示文字（tooltip、圖例共用）：序列標籤格式 → 所在軸格式 → 全圖格式 → amCharts 預設。 */
export function seriesValueText(spec, seriesSpec, field) {
    const format = seriesSpec.labels?.format
        || spec.axes?.[`y${seriesSpec.axis === 2 ? 2 : 1}`]?.format
        || spec.numberFormat;

    return format ? `{${field}.formatNumber("${format}")}` : `{${field}}`;
}

export function legendValueText(spec, seriesSpec, field) {
    return `[bold]${seriesValueText(spec, seriesSpec, field)}[/]`;
}

function createSeries(ctx, seriesSpec, axes) {
    const { root, spec, chart } = ctx;
    const horizontal = spec.type === 'bar';
    const kind = seriesKind(spec, seriesSpec);
    const yAxis = horizontal ? axes.category : (seriesSpec.axis === 2 ? axes.y2 : axes.y1);
    const xAxis = horizontal ? axes.value : axes.x;
    const settings = {
        name: seriesSpec.name,
        xAxis,
        yAxis,
        stacked: !!seriesSpec.stacked,
        tooltip: am5.Tooltip.new(root, {
            labelText: seriesSpec.tooltip || `{name}: ${seriesValueText(spec, seriesSpec, horizontal ? 'valueX' : 'valueY')}`,
        }),
    };

    if (spec.legendValues) {
        // 圖例數值：游標停在某點時顯示該點的值；離開圖表時清空
        settings.legendValueText = legendValueText(spec, seriesSpec, horizontal ? 'valueX' : 'valueY');
        settings.legendRangeValueText = '';
    }

    if (seriesSpec.color) {
        settings.fill = color(seriesSpec.color);
        settings.stroke = color(seriesSpec.color);
    }

    if (horizontal) {
        settings.valueXField = seriesSpec.key;
        settings.categoryYField = spec.categoryField;
    } else {
        settings.valueYField = seriesSpec.key;

        if (spec.dateField) settings.valueXField = spec.dateField;
        else settings.categoryXField = spec.categoryField;
    }

    let series;

    if (kind === 'column') {
        series = chart.series.push(am5xy.ColumnSeries.new(root, settings));
        series.columns.template.setAll({
            strokeOpacity: 0,
            cornerRadiusTL: Number(spec.style?.columnRadius ?? 3),
            cornerRadiusTR: Number(spec.style?.columnRadius ?? 3),
            width: am5.percent(100 - Number(spec.style?.columnGap ?? 20)),
        });
    } else if (kind === 'step') {
        series = chart.series.push(am5xy.StepLineSeries.new(root, settings));
    } else if (seriesSpec.smooth && !horizontal) {
        series = chart.series.push(am5xy.SmoothedXLineSeries.new(root, { ...settings, tension: 0.5 }));
    } else {
        series = chart.series.push(am5xy.LineSeries.new(root, settings));
    }

    if (kind !== 'column') {
        const width = Number(seriesSpec.width || spec.style?.lineWidth || 2);

        series.strokes.template.setAll({
            strokeWidth: width,
            strokeDasharray: seriesSpec.dashed ? [6, 4] : undefined,
            visible: kind !== 'scatter',
        });

        if (kind === 'area' || (spec.type === 'area' && !seriesSpec.type)) {
            series.fills.template.setAll({
                visible: true,
                fillOpacity: Number(spec.style?.areaOpacity ?? 0.25),
            });
        }

        if (kind === 'scatter') {
            series.bullets.push(() => am5.Bullet.new(root, {
                sprite: am5.Circle.new(root, {
                    radius: 4, fill: series.get('fill'), stroke: root.interfaceColors.get('background'), strokeWidth: 1,
                }),
            }));
        }
    }

    if (seriesSpec.labels) {
        series.bullets.push(labelBullet(root, spec, series, seriesSpec, horizontal));
        ctx.labelGroups.push({ series, minGap: seriesSpec.labels.minGap ?? 36, horizontal });
    }

    return series;
}

function valueAxis(ctx, axisNumber, floorZero = false) {
    const { root, spec } = ctx;
    const config = spec.axes?.[`y${axisNumber}`] || {};
    const horizontal = spec.type === 'bar';
    const renderer = horizontal
        ? am5xy.AxisRendererX.new(root, { minGridDistance: 50 })
        : am5xy.AxisRendererY.new(root, { opposite: axisNumber === 2 });
    const axis = am5xy.ValueAxis.new(root, {
        renderer,
        // 柱狀類從 0 起算才不會誇大差距；使用者明確指定 min 時以使用者為準
        min: config.min ?? (floorZero ? 0 : undefined),
        max: config.max,
        logarithmic: config.logarithmic || undefined,
        numberFormat: config.format,
        extraMax: 0.05,
        tooltip: axisTooltip(ctx, horizontal ? 'x' : 'y'),
    });

    if (axisNumber === 2) {
        renderer.grid.template.set('forceHidden', true);
    }

    if (config.title && !horizontal) {
        axis.children.unshift(am5.Label.new(root, {
            text: config.title,
            rotation: axisNumber === 2 ? 90 : -90,
            y: am5.p50,
            centerX: am5.p50,
            fontWeight: '500',
        }));
    }

    return axis;
}

/**
 * 標記線／標記區間（對應 PHP markLine／markBand／markDate／markPeriod）。
 * 這就是 amCharts 的 axis range，只是不用自己組 dataItem。
 */
function applyMarks(ctx) {
    const { root, spec, axes } = ctx;

    (spec.marks || []).forEach((mark) => {
        const dateMark = mark.kind === 'date' || mark.kind === 'period';
        const axis = dateMark
            ? axes.x
            : (spec.type === 'bar' ? axes.value : (mark.axis === 2 ? axes.y2 : axes.y1));

        if (!axis) return;

        const band = mark.kind === 'band' || mark.kind === 'period';
        const tint = mark.color ? color(mark.color) : root.interfaceColors.get('negative');
        const item = axis.makeDataItem(band ? { value: mark.from, endValue: mark.to } : { value: mark.value });
        const range = axis.createAxisRange(item);

        range.get('grid')?.setAll({
            visible: !band,
            stroke: tint,
            strokeOpacity: 0.9,
            strokeWidth: 1.5,
            strokeDasharray: mark.dashed === false ? undefined : [5, 4],
            location: 0,
        });

        if (band) {
            range.get('axisFill')?.setAll({ visible: true, fill: tint, fillOpacity: 0.12 });
        }

        if (mark.label) {
            // 文字放在繪圖區內（貼著線／區間的起點），不要壓到座標軸刻度
            const placement = dateMark
                ? { rotation: -90, centerX: am5.p0, centerY: am5.p0, dx: 4, dy: 0 }
                : { centerX: am5.p0, centerY: am5.p100, dx: 6, dy: -2 };

            range.get('label')?.setAll({
                text: mark.label,
                fill: tint,
                fontWeight: '600',
                fontSize: 12,
                inside: true,
                location: 0,
                background: undefined,
                ...placement,
            });
        }
    });
}

function usesY2(spec) {
    return spec.series.some((series) => series.axis === 2);
}

function buildXY(ctx, rows) {
    const { root, spec } = ctx;
    const horizontal = spec.type === 'bar';
    const zoom = spec.zoom;
    const select = zoom.mode === 'select';
    const chart = root.container.children.push(am5xy.XYChart.new(root, {
        panX: !horizontal && zoom.x && !select,
        panY: zoom.y && !select,
        wheelX: 'panX',
        // 滾輪預設不縮放，否則頁面捲動經過圖表時會被劫持；zoom.wheel 明確開啟
        wheelY: zoom.wheel ? (zoom.x ? 'zoomX' : (zoom.y ? 'zoomY' : 'none')) : 'none',
        pinchZoomX: zoom.x,
        pinchZoomY: zoom.y,
        layout: root.verticalLayout,
    }));

    ctx.chart = chart;

    const axes = {};
    const floorZero = (axisNumber) => spec.series.some((series) => (series.axis || 1) === axisNumber
        && ['column', 'bar'].includes(series.type || spec.type))
        && rows.every((row) => spec.series.every((series) => !(Number(row[series.key]) < 0)));

    if (horizontal) {
        axes.category = chart.yAxes.push(am5xy.CategoryAxis.new(root, {
            categoryField: spec.categoryField,
            renderer: am5xy.AxisRendererY.new(root, { inversed: true, minGridDistance: 24 }),
            tooltip: axisTooltip(ctx, 'y'),
        }));
        axes.category.data.setAll(rows);
        axes.value = chart.xAxes.push(valueAxis(ctx, 1, floorZero(1)));
    } else {
        const renderer = am5xy.AxisRendererX.new(root, { minGridDistance: spec.dateField ? 70 : 40 });

        if (spec.dateField) {
            axes.x = chart.xAxes.push(am5xy.DateAxis.new(root, {
                baseInterval: { timeUnit: spec.time.unit, count: spec.time.count },
                renderer,
                tooltip: axisTooltip(ctx, 'x'),
            }));
        } else {
            axes.x = chart.xAxes.push(am5xy.CategoryAxis.new(root, {
                categoryField: spec.categoryField,
                renderer,
                tooltip: axisTooltip(ctx, 'x'),
            }));
            axes.x.data.setAll(rows);
        }

        axes.y1 = chart.yAxes.push(valueAxis(ctx, 1, floorZero(1)));

        if (usesY2(spec)) {
            axes.y2 = chart.yAxes.push(valueAxis(ctx, 2, floorZero(2)));
        }
    }

    ctx.axes = axes;
    ctx.labelGroups = [];
    ctx.seriesList = spec.series.map((seriesSpec) => ({
        spec: seriesSpec,
        series: createSeries(ctx, seriesSpec, axes),
    }));

    ctx.seriesList.forEach(({ series }) => series.data.setAll(rows));
    ctx.seriesList.forEach(({ spec: seriesSpec, series }) => {
        if (seriesSpec.visible === false) series.hide(0);
    });

    applyMarks(ctx);
    wireCursor(ctx);
    hideZoomOutButton(ctx);

    if (spec.scrollbar?.x && !horizontal) {
        chart.set('scrollbarX', am5.Scrollbar.new(root, { orientation: 'horizontal', height: 14 }));
    }

    if (spec.scrollbar?.y) {
        chart.set('scrollbarY', am5.Scrollbar.new(root, { orientation: 'vertical', width: 14 }));
    }

    if (spec.legend) {
        const legend = chart.children.push(am5.Legend.new(root, { centerX: am5.p50, x: am5.p50, useDefaultMarker: true }));

        if (spec.legendValues) {
            // 固定數值欄寬，游標移動時圖例不會左右跳動
            legend.valueLabels.template.setAll({ minWidth: 72, textAlign: 'right' });
        }

        legend.data.setAll(chart.series.values);
    }

    wireDeclutter(ctx);

    return chart;
}

/* 游標與比對面板 ------------------------------------------------------ */

/*
 * amCharts 原生 UI 元件，各自獨立開關（預設與 amCharts 相同＝顯示）。
 * 全站預設在 config('cg-components.chart.driver_options.amcharts')，單張圖用 driverOptions() 覆寫。
 *   zoomOutButton  藍色圓形還原縮放按鈕
 *   xAxisTooltip   游標在水平軸上的值標籤
 *   yAxisTooltip   游標在垂直軸上的值標籤
 */
function axisTooltip(ctx, orientation) {
    const show = orientation === 'x' ? ctx.spec.xAxisTooltip : ctx.spec.yAxisTooltip;

    return show ? am5.Tooltip.new(ctx.root, {}) : undefined;
}

function hideZoomOutButton(ctx) {
    if (!ctx.spec.zoomOutButton) {
        ctx.chart?.zoomOutButton?.set('forceHidden', true);
    }
}

function wireCursor(ctx) {
    const { root, chart, spec, element } = ctx;
    const mode = spec.cursor;
    const select = spec.zoom.mode === 'select';
    const horizontal = spec.type === 'bar';
    const zoomBehavior = select
        ? (spec.zoom.x && spec.zoom.y ? 'zoomXY' : (spec.zoom.y || horizontal ? 'zoomY' : (spec.zoom.x ? 'zoomX' : 'none')))
        : 'none';

    if (mode === 'none' && zoomBehavior === 'none') {
        return;
    }

    const cursor = chart.set('cursor', am5xy.XYCursor.new(root, {
        behavior: zoomBehavior,
        snapToSeries: mode === 'multi' ? ctx.seriesList.map(({ series }) => series) : undefined,
    }));

    ctx.cursor = cursor;

    const showX = ['cross', 'vertical', 'segment', 'multi'].includes(mode);
    const showY = ['cross', 'horizontal'].includes(mode);

    cursor.lineX.setAll({ visible: showX, strokeDasharray: mode === 'segment' || mode === 'multi' ? [4, 3] : undefined });
    cursor.lineY.setAll({ visible: showY });

    if (mode === 'none') {
        cursor.lineX.set('visible', false);
        cursor.lineY.set('visible', false);
    }

    // segment：只有比對面板；單點 tooltip 全關，避免和面板重複
    if (mode === 'segment') {
        ctx.seriesList.forEach(({ series }) => series.set('tooltip', undefined));
    }

    if (mode === 'none') {
        ctx.seriesList.forEach(({ series }) => series.set('tooltip', undefined));
    }

    const readout = element.querySelector('[data-chart-readout]');

    if (!readout || !['segment', 'multi'].includes(mode) || !ctx.axes.x) {
        return;
    }

    const paint = () => {
        const position = ctx.axes.x.toAxisPosition(cursor.getPrivate('positionX'));
        const rows = [];
        let heading = '';

        ctx.seriesList.forEach(({ spec: seriesSpec, series }) => {
            if (!series.get('visible')) return;

            const item = ctx.axes.x.getSeriesItem(series, position);

            if (!item) return;

            if (!heading) {
                heading = spec.dateField
                    ? root.dateFormatter.format(new Date(item.get('valueX')), "yyyy-MM-dd")
                    : String(item.get('categoryX') ?? '');
            }

            rows.push({
                name: seriesSpec.name,
                value: item.dataContext?.[seriesSpec.key],
                swatch: series.get('stroke') || series.get('fill'),
            });
        });

        readout.replaceChildren();

        if (!rows.length) return;

        const title = document.createElement('div');
        title.className = 'cg-chart__readout-title';
        title.textContent = heading;
        readout.append(title);

        rows.forEach((row) => {
            const line = document.createElement('div');
            line.className = 'cg-chart__readout-row';
            const swatch = document.createElement('span');
            swatch.className = 'cg-chart__swatch';
            swatch.style.background = row.swatch ? row.swatch.toCSSA?.() ?? row.swatch.toCSS?.() ?? '' : '';
            const name = document.createElement('span');
            name.textContent = row.name;
            const value = document.createElement('strong');
            value.textContent = row.value === undefined || row.value === null
                ? '—'
                : root.numberFormatter.format(row.value, '#,###.##');
            line.append(swatch, name, value);
            readout.append(line);
        });
    };

    cursor.events.on('cursormoved', paint);
    cursor.events.on('cursorhidden', () => readout.replaceChildren());
}

/* 標籤避讓 ------------------------------------------------------------ */

function wireDeclutter(ctx) {
    const { root } = ctx;

    if (!ctx.labelGroups.length) {
        return;
    }

    const apply = () => {
        ctx.labelGroups.forEach(({ series, minGap, horizontal }) => {
            const entries = series.dataItems
                .map((dataItem) => {
                    const sprite = dataItem.bullets?.[0]?.get('sprite');
                    const value = dataItem.get(horizontal ? 'valueX' : 'valueY');

                    return sprite ? { sprite, value } : null;
                })
                .filter(Boolean);

            if (!entries.length) return;

            const mean = entries.reduce((sum, entry) => sum + (entry.value || 0), 0) / entries.length;
            const points = entries.map((entry) => {
                const point = entry.sprite.toGlobal({ x: 0, y: 0 });

                return { x: point.x, y: point.y, priority: Math.abs((entry.value || 0) - mean) };
            });
            const visible = declutter(points, minGap);

            entries.forEach((entry, index) => {
                const opacity = visible[index] ? 1 : 0;

                // forceHidden/visible=false 的氣泡不會再被排版，座標會凍結；用 opacity 隱藏才能持續重算
                if (entry.sprite.get('opacity') !== opacity) {
                    entry.sprite.set('opacity', opacity);
                }
            });
        });
    };

    /*
     * 進場動畫與縮放期間氣泡的全域座標還在移動，那時算出來的重疊關係沒有意義。
     * 影格持續結束就一直延後；靜止 180ms 才算一次。套用結果不變時不再觸發新影格，
     * 所以不會無限循環。
     */
    let timer = null;

    root.events.on('frameended', () => {
        clearTimeout(timer);
        timer = setTimeout(apply, 180);
    });
}


/* 圓餅／甜甜圈 --------------------------------------------------------- */

function buildPie(ctx, rows) {
    const { root, spec } = ctx;
    const donut = spec.type === 'donut';
    const first = spec.series[0];
    const chart = root.container.children.push(am5percent.PieChart.new(root, {
        layout: root.verticalLayout,
        innerRadius: donut ? am5.percent(50) : undefined,
    }));
    const series = chart.series.push(am5percent.PieSeries.new(root, {
        name: first.name,
        valueField: first.key,
        categoryField: spec.categoryField,
        alignLabels: true,
    }));

    series.labels.template.setAll({
        text: first.labels?.format
            ? `{category}: {value.formatNumber("${first.labels.format}")}`
            : '{category}: {valuePercentTotal.formatNumber("0.0")}%',
        textType: 'adjusted',
        rotation: first.labels?.angle || undefined,
    });

    if (first.labels === undefined) {
        series.labels.template.set('forceHidden', false);
    }

    series.data.setAll(rows);
    ctx.chart = chart;
    ctx.seriesList = [{ spec: first, series }];
    ctx.axes = {};
    ctx.labelGroups = [];

    if (spec.legend) {
        const legend = chart.children.push(am5.Legend.new(root, { centerX: am5.p50, x: am5.p50 }));
        legend.data.setAll(series.dataItems);
    }

    return chart;
}

/* 甘特圖 -------------------------------------------------------------- */

async function buildGantt(ctx) {
    const { root, spec } = ctx;
    const am5gantt = await import('@amcharts/amcharts5/gantt');
    const options = spec.gantt?.options || {};
    const chart = root.container.children.push(am5gantt.Gantt.new(root, {
        editable: options.editable ?? true,
        durationUnit: options.durationUnit || 'day',
        weekends: options.weekends,
        excludeWeekends: options.excludeWeekends,
        holidays: options.holidays?.map((timestamp) => new Date(timestamp)),
    }));

    chart.yAxis.data.setAll(spec.gantt.categories.map((category) => ({
        ...category,
        color: category.color ? color(category.color) : undefined,
    })));
    chart.series.data.setAll(spec.gantt.items);

    ctx.chart = chart;
    ctx.seriesList = [];
    ctx.axes = {};
    ctx.labelGroups = [];

    return chart;
}

/* 原生 JSON config -------------------------------------------------- */

async function buildRaw(ctx, rows) {
    const { root, spec } = ctx;
    // json 外掛會把 amCharts 所有圖表類型（含 pdfmake）一起拉進來，所以由驅動注入；
    // 單檔互動 HTML 的引擎沒有它，raw 類型在那裡無法匯出
    if (!ctx.loadJson) throw new Error('chart[amcharts]：raw 類型需要 json 外掛（此環境未提供）');

    const json = await ctx.loadJson();
    const config = revive(structuredClone(spec.raw), factory);

    // 慣例：config 的 refs 裡名為 "data" 的那一組，由元件的資料列取代
    (config.refs || []).forEach((group) => {
        if (group && typeof group === 'object' && 'data' in group) {
            group.data = rows;
        }
    });

    const chart = await json.JsonParser.new(root).parse(config, { parent: root.container });

    ctx.chart = chart;
    ctx.seriesList = [];
    ctx.axes = { x: chart?.xAxes?.getIndex?.(0) };
    ctx.labelGroups = [];

    return chart;
}

/* amchart 原生設定合併 ----------------------------------------------- */

function applyMerge(ctx) {
    const merge = ctx.spec.merge;

    if (!merge) return;

    const apply = (target, settings) => {
        if (target && settings) target.setAll(revive(settings, factory));
    };

    apply(ctx.chart, merge.chart);
    apply(ctx.axes.x, merge.xAxis);
    apply(ctx.axes.y1 || ctx.axes.value, merge.yAxis);
    apply(ctx.axes.y2, merge.yAxis2);
    apply(ctx.cursor, merge.cursor);

    safeKeys(merge.series).forEach((key) => {
        const found = ctx.seriesList.find(({ spec: seriesSpec }) => seriesSpec.key === key);

        apply(found?.series, merge.series[key]);
    });
}

/* 匯出 --------------------------------------------------------------- */

/** 匯出期間隱藏縮放按鈕與捲軸這類只對螢幕有意義的控制項。 */
async function withoutChrome(ctx, task) {
    const { chart } = ctx;
    const items = [chart?.zoomOutButton, chart?.get?.('scrollbarX'), chart?.get?.('scrollbarY')].filter(Boolean);

    const before = items.map((item) => item.get('forceHidden', false));

    items.forEach((item) => item.set('forceHidden', true));
    await new Promise((resolve) => setTimeout(resolve, 120));

    try {
        return await task();
    } finally {
        items.forEach((item, index) => item.set('forceHidden', before[index]));
    }
}

/**
 * 中立 tooltip 範本 → amCharts 佔位語法。
 * 中立：{name} {category} {date} {value}；舊的 amCharts 寫法（{valueY}…）原樣放行。
 */
export function neutralTooltip(template, type) {
    const field = type === 'bar' ? 'valueX' : 'valueY';

    return String(template)
        .replaceAll('{value}', '{' + field + '}')
        .replaceAll('{date}', '{dateX}');
}

let warnedNoise = false;

/* 對外介面 ------------------------------------------------------------ */

/**
 * @returns 控制器：dispose / setRows / appendRows / getRange / applyRange / preset / granularity / exportAs
 */
export async function mount(element, inputSpec, rows, options = {}) {
    // 通用規格 → amCharts 專屬設定：只有這個驅動認識 raw／merge 與原生 UI 開關
    const own = (inputSpec.driverOptions && inputSpec.driverOptions.amcharts) || {};
    const spec = {
        ...inputSpec,
        raw: own.raw ?? inputSpec.raw,
        merge: own.merge ?? inputSpec.merge,
        zoomOutButton: own.zoomOutButton !== false,
        xAxisTooltip: own.xAxisTooltip !== false,
        yAxisTooltip: own.yAxisTooltip !== false,
        series: (inputSpec.series || []).map((item) => (item.tooltip
            ? { ...item, tooltip: neutralTooltip(item.tooltip, inputSpec.type) }
            : item)),
    };
    const canvas = element.querySelector('[data-chart-canvas]');

    if (!canvas) {
        throw new Error('chart：找不到 [data-chart-canvas]');
    }

    // SVG（預設）用幾何計算判斷點擊，不讀像素；canvas 在大量資料時較快
    const root = am5.Root.new(canvas, own.renderer !== 'canvas' && am5.SVGRenderer ? { renderer: am5.SVGRenderer } : {});

    // 瀏覽器在 canvas 讀取加雜訊時，amCharts 的按鈕／滑桿／圖例會點不到；只在偵測到雜訊時容錯
    // （SVG renderer 沒有 ghost canvas，tolerateCanvasNoise 會自動略過）
    if (tolerateCanvasNoise(root._renderer) && !warnedNoise) {
        warnedNoise = true;
        console.info('chart[amcharts]：偵測到瀏覽器對 canvas 讀取加入雜訊（防指紋保護），已啟用命中判斷容錯。');
    }
    const ctx = { root, spec, element, loadJson: options.loadJson, chart: null, axes: {}, seriesList: [], labelGroups: [], cursor: null };
    let current = rows;
    let exporting = null;
    let applying = false;
    let rangeTimer = null;
    // 最後一次「已知」的範圍（自己發佈或遠端套用）。amCharts 初始化時也會觸發
    // start/end 事件；沒有這個比對，每次載入都會多送一次 0..1，
    // 還會把其他分頁已經縮放好的範圍洗掉。
    let known = { start: 0, end: 1 };

    await applyThemes(root, spec);

    if (spec.numberFormat) {
        root.numberFormatter.set('numberFormat', spec.numberFormat);
    }

    if (spec.type === 'gantt') await buildGantt(ctx);
    else if (spec.type === 'raw') await buildRaw(ctx, rows);
    else if (spec.type === 'pie' || spec.type === 'donut') buildPie(ctx, rows);
    else buildXY(ctx, rows);

    applyMerge(ctx);

    // 匯出模組由驅動注入（drivers/amcharts/index.js）：單檔互動 HTML 的引擎不帶匯出，
    // 也就不會把 PDF 字型（每套數 MB）一起打包進去
    const exportModule = spec.export && options.exporting ? await options.exporting() : null;

    exporting = exportModule ? await exportModule.createExporting(ctx, rows) : null;

    // 沒有資料時游標只會顯示 NaN 與空白指標；預設關掉，spec.emptyCursor 可選擇保留。
    const dataPresent = () => ['gantt', 'raw'].includes(spec.type) || hasData(current, spec);
    // XYCursor 每次移動都會自己把 forceHidden 設回 false，所以改攔截 handleMove。
    let cursorBlocked = false;

    if (ctx.cursor) {
        const move = ctx.cursor.handleMove.bind(ctx.cursor);

        ctx.cursor.handleMove = (point, skipEvent, originalEvent) => {
            if (cursorBlocked) {
                ctx.cursor.hide(0);
                return;
            }

            move(point, skipEvent, originalEvent);
        };
    }

    const syncCursor = () => {
        cursorBlocked = !spec.emptyCursor && !dataPresent();

        if (cursorBlocked) ctx.cursor?.hide(0);
    };

    syncCursor();

    const xAxis = ctx.axes.x;

    const range = () => {
        if (!xAxis) return null;

        return clampRange(xAxis.get('start'), xAxis.get('end'));
    };

    if (xAxis && options.onRange) {
        const notify = () => {
            if (applying) return;

            clearTimeout(rangeTimer);
            rangeTimer = setTimeout(() => {
                const value = range();

                if (value && !sameRange(value, known)) {
                    known = value;
                    options.onRange(value);
                }
            }, 150);
        };

        xAxis.on('start', notify);
        xAxis.on('end', notify);
    }

    if (options.hook) {
        await options.hook({
            am5, am5xy, am5percent, root, chart: ctx.chart, spec, element,
            axes: ctx.axes, series: ctx.seriesList.map(({ series }) => series), cursor: ctx.cursor,
        });
    }

    ctx.chart?.appear?.(600, 50);

    const timeBounds = () => {
        const field = spec.dateField;
        const values = current.map((row) => row[field]).filter(Number.isFinite);

        return values.length ? [Math.min(...values), Math.max(...values)] : null;
    };

    return {
        root,
        range,

        applyRange(value) {
            const next = clampRange(value?.start, value?.end);

            if (!xAxis || !next || sameRange(next, range())) return;

            known = next;
            applying = true;
            xAxis.zoom(next.start, next.end, 0);
            setTimeout(() => { applying = false; }, 200);
        },

        /**
         * 套用預設範圍。縮放是動畫，這裡讀到的 range() 還是舊值，
         * 所以不回傳範圍；動畫結束後 start/end 事件會發佈最終範圍
         * （同步與 syncCall 都只看那一次）。回傳是否有套用。
         */
        preset(name) {
            const bounds = timeBounds();

            if (!xAxis || !bounds || !spec.dateField) return false;

            if (name === 'all') {
                xAxis.zoom(0, 1);

                return true;
            }

            const picked = presetBounds(name, bounds[0], bounds[1]);

            if (!picked) return false;

            xAxis.zoomToValues(picked[0], picked[1]);

            return true;
        },

        resetZoom() {
            xAxis?.zoom(0, 1);
            ctx.axes.y1?.zoom?.(0, 1);
        },

        /** 本地彙總粒度（day/week/month…）；空字串＝還原。 */
        granularity(unit) {
            if (!xAxis || !spec.dateField) return;

            if (!unit) {
                xAxis.set('groupData', false);

                return;
            }

            xAxis.setAll({ groupData: true, groupIntervals: [{ timeUnit: unit, count: 1 }] });
        },

        setRows(next) {
            current = next;
            ctx.axes.category?.data.setAll(next);

            if (spec.type !== 'raw') {
                ctx.axes.x?.data?.setAll?.(next);
                ctx.seriesList.forEach(({ series }) => series.data.setAll(next));
                exporting?.set('dataSource', next);
            }

            syncCursor();
        },

        appendRows(extra, limit = 0) {
            const merged = limit > 0
                ? current.concat(extra).slice(-limit)
                : current.concat(extra);

            this.setRows(merged);
        },

        /** 目前是否有可畫的資料（甘特圖／原生設定不由資料列決定，永遠視為有）。 */
        hasData() {
            return dataPresent();
        },

        async exportAs(format) {
            if (!exporting) throw new Error('Export is not enabled for this chart');

            if (format === 'html') {
                await exportModule.downloadStandalone({ spec: inputSpec, rows: current, element });

                return;
            }

            await withoutChrome(ctx, () => (format === 'print' ? exporting.print() : exporting.download(format)));
        },

        dispose() {
            clearTimeout(rangeTimer);
            root.dispose();
        },
    };
}

export { mergeSettings };
