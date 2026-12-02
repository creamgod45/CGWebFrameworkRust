/**
 * 頁面頂端的載入指示條。
 *
 * 設計取捨：
 *   - 延遲 150ms 才顯示。多數 render-blade 請求在區網內是幾十毫秒，
 *     無條件顯示只會看到一閃而過的橫條，比沒有還吵。
 *   - 進度是假的（trickle 到 90% 就停）。fetch 拿不到伺服器端的實際進度，
 *     假裝知道反而會卡在某個數字不動；緩慢逼近再一次補到 100% 比較不彆扭。
 *   - 用計數器而不是布林。同時有多個請求（例如 page 換頁後接力渲染
 *     好幾個 data-render-auto 容器）時，第一個完成不能就把條子收掉。
 *   - 尊重 prefers-reduced-motion：關掉 trickle 動畫，只做顯示與隱藏。
 */

import { begin as tabBusyBegin, end as tabBusyEnd } from './tabBusy.js';

const SHOW_DELAY = 150;
const TRICKLE_INTERVAL = 300;
const CEILING = 90;

let bar = null;
let pending = 0;
let value = 0;
let showTimer = null;
let trickleTimer = null;

const reduceMotion = () =>
    window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

function element() {
    if (bar) {
        return bar;
    }

    bar = document.createElement('div');
    bar.className = 'cg-progress';
    bar.setAttribute('role', 'progressbar');
    bar.setAttribute('aria-hidden', 'true');
    bar.setAttribute('aria-valuemin', '0');
    bar.setAttribute('aria-valuemax', '100');

    const fill = document.createElement('div');
    fill.className = 'cg-progress-fill';
    bar.appendChild(fill);

    document.body.appendChild(bar);

    return bar;
}

function paint(percent) {
    value = percent;

    const node = element();
    node.querySelector('.cg-progress-fill').style.width = percent + '%';
    node.setAttribute('aria-valuenow', String(Math.round(percent)));
}

function show() {
    // 分頁上的轉圈：主執行緒被 DOM 更新卡住時它還會動，見 tabBusy.js
    tabBusyBegin();

    element().classList.add('is-visible');
    element().setAttribute('aria-hidden', 'false');

    paint(8);

    if (reduceMotion()) {
        return;
    }

    // 越接近上限走得越慢，看起來像「還在做，只是比較久」
    trickleTimer = setInterval(() => {
        const remaining = CEILING - value;

        if (remaining <= 0.5) {
            return;
        }

        paint(value + remaining * 0.18);
    }, TRICKLE_INTERVAL);
}

function hide() {
    const node = element();

    paint(100);

    node.classList.add('is-done');

    setTimeout(() => {
        node.classList.remove('is-visible', 'is-done');
        node.setAttribute('aria-hidden', 'true');
        // 收完才歸零，不然會看到條子倒著縮回去
        paint(0);
    }, 250);
}

function clearTimers() {
    clearTimeout(showTimer);
    clearInterval(trickleTimer);
    showTimer = null;
    trickleTimer = null;
}

export function start() {
    pending += 1;

    if (pending > 1) {
        return;
    }

    clearTimers();
    showTimer = setTimeout(show, SHOW_DELAY);
}

export function done() {
    pending = Math.max(0, pending - 1);

    if (pending > 0) {
        return;
    }

    clearTimers();
    tabBusyEnd();

    // 還沒真的顯示就結束（請求夠快）—— 直接收掉，不要閃一下
    if (!bar || !bar.classList.contains('is-visible')) {
        return;
    }

    hide();
}

/** 意外狀況的保險，例如換頁後 body 被整個換掉 */
export function reset() {
    pending = 0;
    clearTimers();
    tabBusyEnd();

    if (bar) {
        bar.remove();
        bar = null;
    }

    value = 0;
}

window.cgProgress = { start, done, reset };

export default { start, done, reset };
