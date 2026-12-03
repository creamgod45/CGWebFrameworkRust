import CGEvent from '../../cg/Events/Event.js';
import state from '../../cg/state.js';
import { permit } from '../../cg/renderObject.js';
import { callLinker } from '../../cg/linker.js';

/**
 * 管理端表格的勾選與批次動作。
 *
 * **這是整個問題單模組唯一的模組級 JS**，而且只有一個理由：
 * 屬性層沒有「把一個陣列從客戶端狀態塞進呼叫參數」的寫法。
 * 勾選本身是純前端的事（選了什麼不需要伺服器知道，也不該每勾一次
 * 打一趟伺服器），但送出批次動作時要把那份清單變成 args.ids。
 *
 * 其餘的互動 —— 篩選、排序、分頁、單列指派、單列狀態 —— 全部是屬性，
 * 沒有對應的 JS。
 *
 * 選取狀態放在 issueAdminSelection 命名空間，跟表格本身（issueAdmin）
 * 分開：批次動作完成後伺服器會回 state.clear{scope:'issueAdminSelection'}，
 * 清掉選取但不動篩選條件。
 */

const SELECTION = 'issueAdminSelection';
const KEY = 'ids';

function make(name, handle) {
    function Event() {
        CGEvent.call(this, name);
    }

    Event.eventName = name;
    Event.prototype = Object.create(CGEvent.prototype);
    Event.prototype.constructor = Event;
    Event.prototype.handle = handle;

    CGEvent.register(Event);

    return Event;
}

/** 選取清單。跟表格的命名空間分開，才能單獨清掉 */
function selection() {
    return state.scope(SELECTION);
}

function ids() {
    const value = selection().get(KEY, []);

    return Array.isArray(value) ? value : [];
}

/** 選了幾個要畫在畫面上，所以寫進表格自己的命名空間 */
function publish(element, list) {
    const { ok, name } = permit(element, 'state:write');

    if (!ok) {
        return;
    }

    selection().set(KEY, list);

    const scope = state.scope(name);
    scope.set('selectedCount', list.length);
    scope.set('hasSelection', list.length > 0);
}

/* 勾選 ---------------------------------------------------------------- */

export const IssueAdminSelectEvent = make('issueAdminSelect', function (element) {
    const id = Number(element.dataset.issueSelect);

    if (!id) {
        return null;
    }

    const list = ids().filter((value) => value !== id);

    if (element.checked) {
        list.push(id);
    }

    publish(element, list);

    return list.length;
});

export const IssueAdminSelectAllEvent = make('issueAdminSelectAll', function (element) {
    const boxes = Array.from(document.querySelectorAll('[data-issue-select]'));

    boxes.forEach((box) => { box.checked = element.checked; });

    publish(element, element.checked ? boxes.map((box) => Number(box.dataset.issueSelect)) : []);

    return null;
});

/* 批次送出 ------------------------------------------------------------ */

/**
 * 把選取清單 + 下拉的值組成參數送出去。
 *
 * 送上去的 ids **完全不可信** —— 伺服器對每一張單都會重新過 policy，
 * 擋下來的算「跳過」而不是整批失敗（見 IssueAdminLinker::bulkStatus）。
 */
export const IssueAdminBulkEvent = make('issueAdminBulk', function (element) {
    const action = element.dataset.paramAction;
    const list = ids();

    if (list.length === 0) {
        return null;
    }

    const { ok, name } = permit(element, 'state:write');

    if (!ok) {
        return null;
    }

    const scope = state.scope(name);
    const args = { ids: list };

    if (action === 'bulkStatus') {
        args.status = scope.get('bulkStatus', '');

        if (!args.status) {
            return null;
        }
    }

    if (action === 'bulkAssign') {
        args.user = Number(scope.get('bulkHandler', 0));

        if (!args.user) {
            return null;
        }
    }

    const confirmText = element.dataset.paramConfirm;

    const send = () => callLinker(element, action, args);

    if (!confirmText) {
        return send();
    }

    // 破壞性批次動作要二次確認。用的是同一支具名動作，樣式與行為一致
    return window.notify.callout(confirmText, (c) => {
        c.danger().title(element.textContent.trim()).abort().cancel();
    }).then((answer) => (answer.key === 'abort' ? send() : null));
});
