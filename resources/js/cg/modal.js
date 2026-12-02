import state from './state.js';
import { permit } from './renderObject.js';

/**
 * 彈出視窗 —— 中心彈出、左側抽屜、右側抽屜。
 *
 * 開關這件事是**純客戶端狀態**，不問伺服器：
 *
 *   <section @renderObject('ticketList', ['render', 'state:read', 'state:write'])>
 *       <button data-state-set="newTicket=true">開新工單</button>
 *
 *       <div class="cg-modal cg-modal--center" data-modal="newTicket" hidden>
 *           <div class="cg-modal-backdrop" data-modal-dismiss></div>
 *           <div class="cg-modal-panel">…</div>
 *       </div>
 *   </section>
 *
 * 也就是說「打開／關閉」不會產生任何請求。要換裡面的內容才用 renderBlade
 * （@renderInline 在伺服器就渲染好，或觸發鈕上掛 @renderBlade 指到
 * 視窗的 body），linker 只留給真的需要伺服器判斷的事。
 *
 * 這一支負責屬性層做不到的那幾件事：
 *   1. 進場／退場的兩段式動畫（退場要等 transition 結束才 hidden）
 *   2. Esc 與遮罩點擊關閉（data-modal-static 可以擋掉）
 *   3. 焦點：開啟時移進去、Tab 不會跑出去、關閉時還給原本的元素
 *   4. 背景捲動鎖定（多個視窗疊起來時用計數，不是布林）
 *
 * 顯示與否**不用 data-state-show**：那個屬性直接寫 hidden，動畫來不及跑。
 * 這裡自己訂閱同一個 key，語意一樣，只是多了退場那一段。
 *
 * 這支不掛 window。頁面唯一的入口是屬性，而屬性要先過 @renderObject
 * 的允許清單 —— 讀狀態要 state:read，遮罩／Esc 關閉要 state:write。
 */

/** 退場動畫的保險絲：transitionend 沒來（display:none、prefers-reduced-motion）也要收掉 */
const LEAVE_TIMEOUT = 400;

/** 目前開著的視窗，後進先出 —— Esc 關的是最上面那個 */
const openStack = [];

/** 元素 → 這個視窗的控制器，避免重複綁定（renderBlade 會重掃同一段 DOM） */
const wired = new WeakMap();

/**
 * 已綁定的視窗。用得到的只有「掃掉被換走的節點」這件事 ——
 * page 模式會把整個 body 換掉，訂閱卻還活著，會對死節點加 class，
 * 而且它如果正開著，捲動鎖定就永遠解不開。
 *
 * 作法與 stateBind.js 的 sweep() 一樣：不需要呼叫端配合，也就不會有人忘記。
 */
const bindings = new Set();

function sweep() {
    bindings.forEach((entry) => {
        if (entry.controller.element.isConnected) {
            return;
        }

        entry.off();

        const at = openStack.indexOf(entry.controller);

        if (at !== -1) {
            openStack.splice(at, 1);
        }

        wired.delete(entry.controller.element);
        bindings.delete(entry);
    });

    lockScroll();
}

function lockScroll() {
    document.documentElement.classList.toggle('cg-modal-lock', openStack.length > 0);
}

const FOCUSABLE = [
    'a[href]', 'button:not([disabled])', 'input:not([disabled]):not([type=hidden])',
    'select:not([disabled])', 'textarea:not([disabled])', '[tabindex]:not([tabindex="-1"])',
].join(',');

function focusables(root) {
    return Array.from(root.querySelectorAll(FOCUSABLE)).filter(
        (node) => !node.hidden && node.offsetParent !== null
    );
}

/**
 * 綁一個視窗。
 *
 * @param {Element} element 帶 data-modal 的容器
 */
function wire(element) {
    if (wired.has(element)) {
        return;
    }

    const key = (element.dataset.modal || '').trim();

    if (!key) {
        console.warn('data-modal 需要狀態 key（開關就記在這個 key 上）', element);

        return;
    }

    const read = permit(element, 'state:read');

    if (!read.ok) {
        return;
    }

    const store = state.scope(read.name);

    // 關閉要寫狀態。沒有 state:write 的話視窗仍然開得起來（由外面的
    // data-state-set 寫入），只是 Esc 與遮罩不生效 —— permit() 已經 warn 過
    const canWrite = permit(element, 'state:write').ok;
    const isStatic = element.hasAttribute('data-modal-static');

    const panel = element.querySelector('.cg-modal-panel') || element;

    let leaveTimer = null;
    let opened = false;
    let restoreTo = null;

    const close = () => {
        if (canWrite) {
            store.set(key, false);
        }
    };

    const paint = (value) => {
        const wanted = Boolean(value);

        if (wanted === opened) {
            return;
        }

        opened = wanted;

        if (wanted) {
            clearTimeout(leaveTimer);

            // 記住是誰打開的，關閉後焦點要還回去
            restoreTo = document.activeElement;

            element.classList.remove('is-leaving');
            element.hidden = false;

            openStack.push(controller);
            lockScroll();

            /*
             * 強制算一次版面。不讀這一下，瀏覽器會把「拿掉 hidden」與
             * 「加上 is-open」併成同一次樣式計算 —— transition 沒有起點，
             * 進場就變成硬切。
             */
            void element.offsetWidth;

            element.classList.add('is-open');

            const first = element.dataset.modalFocus
                ? panel.querySelector(element.dataset.modalFocus)
                : focusables(panel)[0];

            // 沒有可聚焦的元素就聚焦面板自己（模板已經給了 tabindex="-1"）
            (first || panel).focus({ preventScroll: true });

            return;
        }

        const at = openStack.indexOf(controller);

        if (at !== -1) {
            openStack.splice(at, 1);
        }

        lockScroll();

        element.classList.remove('is-open');
        element.classList.add('is-leaving');

        const settle = () => {
            clearTimeout(leaveTimer);

            // 這段期間可能又被打開，那就什麼都不做
            if (opened) {
                return;
            }

            element.classList.remove('is-leaving');
            element.hidden = true;
        };

        panel.addEventListener('transitionend', settle, { once: true });
        leaveTimer = setTimeout(settle, LEAVE_TIMEOUT);

        if (restoreTo && restoreTo.isConnected) {
            restoreTo.focus({ preventScroll: true });
        }

        restoreTo = null;
    };

    const controller = { element: element, close: close, isStatic: isStatic };

    // 遮罩：點在遮罩本身才算，點在面板裡冒泡上來的不算
    element.addEventListener('click', (event) => {
        if (isStatic) {
            return;
        }

        const dismiss = event.target.closest('[data-modal-dismiss]');

        if (dismiss && element.contains(dismiss)) {
            close();
        }
    });

    // Tab 不准跑出這個視窗
    element.addEventListener('keydown', (event) => {
        if (event.key !== 'Tab') {
            return;
        }

        const items = focusables(panel);

        if (items.length === 0) {
            event.preventDefault();

            return;
        }

        const first = items[0];
        const last = items[items.length - 1];

        if (event.shiftKey && document.activeElement === first) {
            event.preventDefault();
            last.focus();
        } else if (!event.shiftKey && document.activeElement === last) {
            event.preventDefault();
            first.focus();
        }
    });

    wired.set(element, controller);

    bindings.add({ controller: controller, off: store.subscribe(key, paint) });

    // 伺服器渲染時就已經是開的（驗證失敗重畫的表單）也要接得上
    paint(store.get(key));
}

/**
 * Esc 關掉最上面那個。掛在 document 上而不是每個視窗一份：
 * 焦點可能在面板外（剛被 renderBlade 換掉的節點），那時 element 收不到。
 */
document.addEventListener('keydown', (event) => {
    if (event.key !== 'Escape' || openStack.length === 0) {
        return;
    }

    const top = openStack[openStack.length - 1];

    if (top.isStatic) {
        return;
    }

    event.preventDefault();
    top.close();
});

/**
 * 掃一段 DOM 並綁定。時機與 bindState() 一樣：頁面 boot 一次，
 * renderBlade 每次插入內容再一次。
 *
 * @param {Document|Element|ShadowRoot} root
 */
export function bindModals(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    sweep();

    root.querySelectorAll('[data-modal]').forEach((element) => wire(element));
}

/*
 * 用事件而不是讓 renderBlade 直接呼叫這一支 —— 理由與 linker.js 相同：
 * 反向 import 會讓相依圖多一條回頭路。
 */
document.addEventListener('cg:rendered', (event) => bindModals(event.detail.root));

export default bindModals;
