/**
 * Table 互動強化。伺服器輸出的 HTML 在沒有 JavaScript 時已經可用（GET 表單、真實連結、
 * :target 展開），這裡只做「更快、更順」的那一層：
 *
 *   展開列        [data-table-detail-toggle]  #anchor → 多列同時切換，維護 aria-expanded
 *   群組收合      [data-table-group-toggle]   切換 tbody.is-collapsed
 *   複製          [data-table-copy]           寫入剪貼簿並以 aria-live 宣告
 *   欄位切換      [data-table-column-toggle]  不重新載入即時顯示／隱藏，並更新 URL
 *   欄位排序      th[data-table-column]       拖曳表頭或欄位選單的 ↑↓；順序寫進 URL
 *   列排序        [data-table-row-handle]     拖曳或方向鍵移動列，放開時送出 Linker
 *
 * 版面含有跨欄（ColumnGroup、colspan、轉置）時（data-table-layout="complex"），
 * 欄位切換與排序改為導向新 URL，由伺服器重新輸出，避免在前端錯算 colspan。
 * 每張表各自綁定、各自保存狀態，同頁多張表互不影響。
 *
 * Linker 導覽（Table::linkerNavigation()，[data-table-linker]）：原本會整頁導覽的
 * 連結、工具列表單與欄位順序，改把目標狀態的 query string 送給外層 @linker 的方法，
 * 由伺服器回 render.fragment 重畫。目前狀態記在 data-table-url，不寫進網址列。
 */
import { callLinker } from './linker.js';

const wired = new WeakSet();

function linkerMethod(shell) {
    return shell?.dataset.tableLinker || null;
}

function linkerExtra(shell) {
    try {
        const parsed = JSON.parse(shell.dataset.tableLinkerExtra || '{}');

        return parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? parsed : {};
    } catch {
        return {};
    }
}

/** 把目標狀態交給 Linker；query 不含開頭的「?」。 */
function linkerNavigate(shell, query) {
    return callLinker(shell, linkerMethod(shell), { ...linkerExtra(shell), query: query.replace(/^\?/, '') });
}

/** 目前表格狀態的網址：Linker 模式記在 shell 上，一般模式就是網址列。 */
function currentUrl(shell) {
    return (linkerMethod(shell) && shell.dataset.tableUrl) || window.location.href;
}

function once(element, key) {
    const marker = `tableBound${key}`;

    if (element.dataset[marker] === '1') {
        return false;
    }

    element.dataset[marker] = '1';

    return true;
}

function announce(shell, message) {
    const live = shell.querySelector('[data-table-live]');

    if (live) {
        live.textContent = '';
        window.setTimeout(() => {
            live.textContent = message;
        }, 30);
    }
}

// ── 展開列 ────────────────────────────────────────────────────────────

function toggleDetail(button, open) {
    const target = document.getElementById(button.getAttribute('aria-controls'));

    if (!target) {
        return;
    }

    const next = open ?? button.getAttribute('aria-expanded') !== 'true';
    button.setAttribute('aria-expanded', next ? 'true' : 'false');
    target.classList.toggle('is-open', next);

    // :target 會蓋過收合，關閉時把 hash 拿掉。
    if (!next && window.location.hash === `#${target.id}`) {
        window.history.replaceState(window.history.state, '', window.location.pathname + window.location.search);
    }
}

function wireDetail(button) {
    if (!once(button, 'Detail')) {
        return;
    }

    button.addEventListener('click', (event) => {
        event.preventDefault();
        toggleDetail(button);
    });
    button.addEventListener('keydown', (event) => {
        // role="button" 的 <a> 原生只回應 Enter；補上 Space。
        if (event.key === ' ') {
            event.preventDefault();
            toggleDetail(button);
        }
    });

    if (window.location.hash !== '' && window.location.hash === button.getAttribute('href')) {
        toggleDetail(button, true);
    }
}

// ── 群組收合 ──────────────────────────────────────────────────────────

function wireGroup(button) {
    if (!once(button, 'Group')) {
        return;
    }

    button.hidden = false;
    button.addEventListener('click', () => {
        const body = document.getElementById(button.getAttribute('aria-controls'));
        const open = button.getAttribute('aria-expanded') !== 'true';
        button.setAttribute('aria-expanded', open ? 'true' : 'false');
        body?.classList.toggle('is-collapsed', !open);
    });
}

// ── 複製 ──────────────────────────────────────────────────────────────

async function writeClipboard(text) {
    if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);

        return;
    }

    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    document.execCommand('copy');
    area.remove();
}

function wireCopy(shell, button) {
    if (!once(button, 'Copy')) {
        return;
    }

    button.hidden = false;
    button.addEventListener('click', async (event) => {
        event.preventDefault();
        event.stopPropagation();

        try {
            await writeClipboard(button.dataset.tableCopy ?? '');
            button.classList.add('is-copied');
            announce(shell, '已複製');
            window.setTimeout(() => button.classList.remove('is-copied'), 1500);
        } catch (error) {
            announce(shell, '無法複製');
        }
    });
}

// ── URL 與表單同步 ───────────────────────────────────────────────────

/** 'orders[columns][]' → 刪除 orders[columns][]、orders[columns][0]… 再寫入新值 */
function setArrayParam(params, name, values) {
    const base = name.endsWith('[]') ? name.slice(0, -2) : name;
    const pattern = new RegExp(`^${base.replace(/[[\]]/g, '\\$&')}\\[\\d*\\]$`);

    Array.from(params.keys()).forEach((key) => {
        if (pattern.test(key)) {
            params.delete(key);
        }
    });

    values.forEach((value) => params.append(`${base}[]`, value));
}

function rewriteUrl(href, name, values) {
    const url = new URL(href, window.location.href);
    setArrayParam(url.searchParams, name, values);

    return url.toString();
}

function syncState(shell, name, values, { skipForm } = {}) {
    if (linkerMethod(shell)) {
        shell.dataset.tableUrl = rewriteUrl(currentUrl(shell), name, values);
    } else {
        window.history.replaceState(window.history.state, '', rewriteUrl(window.location.href, name, values));
    }

    // 表格內的排序、分頁、重設連結也要帶上新狀態，否則點下去會回到舊的。
    shell.querySelectorAll('a[href]').forEach((link) => {
        const href = link.getAttribute('href');

        if (href && !href.startsWith('#')) {
            link.setAttribute('href', rewriteUrl(href, name, values));
        }
    });

    const base = name.endsWith('[]') ? name.slice(0, -2) : name;
    const pattern = new RegExp(`^${base.replace(/[[\]]/g, '\\$&')}\\[\\d*\\]$`);

    shell.querySelectorAll('form[data-table-state-form]').forEach((form) => {
        if (form === skipForm) {
            return;
        }

        form.querySelectorAll('input[type="hidden"]').forEach((input) => {
            if (pattern.test(input.name)) {
                input.remove();
            }
        });

        values.forEach((value) => {
            const input = document.createElement('input');
            input.type = 'hidden';
            input.name = `${base}[]`;
            input.value = value;
            form.prepend(input);
        });
    });
}

function navigate(shell, name, values) {
    const target = rewriteUrl(currentUrl(shell), name, values);

    if (linkerMethod(shell)) {
        linkerNavigate(shell, new URL(target).search);

        return;
    }

    window.location.assign(target);
}

function cellsOf(shell, key) {
    return shell.querySelectorAll(`table [data-column="${CSS.escape(key)}"]`);
}

// ── 欄位切換 ──────────────────────────────────────────────────────────

function wireColumnToggle(shell, checkbox) {
    if (!once(checkbox, 'Toggle')) {
        return;
    }

    checkbox.addEventListener('change', () => {
        const form = checkbox.form;
        const name = shell.dataset.tableColumnsName;
        const checked = Array.from(form.querySelectorAll('[data-table-column-toggle]'))
            .filter((input) => input.checked)
            .map((input) => input.value);
        const cells = cellsOf(shell, checkbox.value);

        // 初始隱藏的欄位不在 DOM 裡；跨欄版面無法安全改 colspan：交給伺服器。
        if (shell.dataset.tableLayout === 'complex' || cells.length === 0) {
            form.requestSubmit();

            return;
        }

        cells.forEach((cell) => {
            cell.hidden = !checkbox.checked;
        });
        syncState(shell, name, ['', ...checked], { skipForm: form });
        announce(shell, `${checkbox.checked ? '顯示' : '隱藏'}欄位`);
    });
}

// ── 欄位排序 ──────────────────────────────────────────────────────────

function headerOrder(shell) {
    const rows = shell.querySelectorAll('table thead tr');
    const order = [];

    rows[0]?.querySelectorAll('th[data-table-column]').forEach((th) => {
        order.push(th.dataset.tableColumn);

        if (th.hasAttribute('data-column-group')) {
            rows[1]?.querySelectorAll(`th[data-table-parent="${CSS.escape(th.dataset.tableColumn)}"]`).forEach((child) => {
                order.push(child.dataset.tableColumn);
            });
        }
    });

    return order;
}

function applyColumnOrder(shell, order) {
    const name = shell.dataset.tableOrderName;

    if (shell.dataset.tableLayout === 'complex') {
        navigate(shell, name, order);

        return;
    }

    const position = new Map(order.map((key, index) => [key, index]));

    shell.querySelectorAll('table tr').forEach((row) => {
        const cells = Array.from(row.children).filter((cell) => cell.hasAttribute('data-column'));

        if (cells.length < 2) {
            return;
        }

        cells
            .sort((a, b) => (position.get(a.dataset.column) ?? 1e6) - (position.get(b.dataset.column) ?? 1e6))
            .forEach((cell) => row.appendChild(cell));
    });

    const list = shell.querySelector('.cg-table-columns__list');

    if (list) {
        Array.from(list.querySelectorAll('[data-table-menu-column]'))
            .sort((a, b) => (position.get(a.dataset.tableMenuColumn) ?? 1e6) - (position.get(b.dataset.tableMenuColumn) ?? 1e6))
            .forEach((item) => list.appendChild(item));
    }

    syncState(shell, name, order);
    announce(shell, '已調整欄位順序');
}

function wireColumnDrag(shell) {
    if (!shell.hasAttribute('data-table-reorderable-columns') || !once(shell, 'ColumnDrag')) {
        return;
    }

    let dragged = null;

    shell.addEventListener('dragstart', (event) => {
        const th = event.target.closest?.('th[data-table-column]');

        if (!th || !shell.contains(th)) {
            return;
        }

        dragged = th;
        th.classList.add('is-dragging');
        event.dataTransfer.effectAllowed = 'move';
        event.dataTransfer.setData('text/plain', th.dataset.tableColumn);
    });

    const target = (event) => {
        const th = event.target.closest?.('th[data-table-column]');

        // 只能在同一層（同一個 ColumnGroup 或頂層）之間移動。
        if (!dragged || !th || th === dragged || (th.dataset.tableParent ?? '') !== (dragged.dataset.tableParent ?? '')) {
            return null;
        }

        return th;
    };

    shell.addEventListener('dragover', (event) => {
        const th = target(event);

        if (th) {
            event.preventDefault();
            shell.querySelectorAll('.is-drop-target').forEach((el) => el.classList.remove('is-drop-target'));
            th.classList.add('is-drop-target');
        }
    });

    shell.addEventListener('drop', (event) => {
        const th = target(event);

        if (!th) {
            return;
        }

        event.preventDefault();
        const rect = th.getBoundingClientRect();
        th.parentNode.insertBefore(dragged, event.clientX > rect.left + rect.width / 2 ? th.nextSibling : th);
        applyColumnOrder(shell, headerOrder(shell));
    });

    shell.addEventListener('dragend', () => {
        dragged?.classList.remove('is-dragging');
        shell.querySelectorAll('.is-drop-target').forEach((el) => el.classList.remove('is-drop-target'));
        dragged = null;
    });

    // 鍵盤替代方案：欄位選單裡的 ↑↓。
    shell.querySelectorAll('[data-table-column-move]').forEach((group) => {
        group.hidden = false;
        group.querySelectorAll('button').forEach((button) => {
            button.addEventListener('click', () => {
                const item = button.closest('[data-table-menu-column]');
                const sibling = Number(button.dataset.direction) < 0 ? item.previousElementSibling : item.nextElementSibling;

                if (!sibling?.hasAttribute('data-table-menu-column')) {
                    return;
                }

                item.parentNode.insertBefore(item, Number(button.dataset.direction) < 0 ? sibling : sibling.nextSibling);
                button.focus();
                applyColumnOrder(shell, Array.from(item.parentNode.querySelectorAll('[data-table-menu-column]')).map((el) => el.dataset.tableMenuColumn));
            });
        });
    });
}

// ── 列排序 ────────────────────────────────────────────────────────────

/** 一筆資料＝主列＋（可能有的）展開列，移動時要一起走。 */
function rowUnit(row) {
    const next = row.nextElementSibling;

    return next?.classList.contains('cg-table__detail-row') ? [row, next] : [row];
}

function submitRowOrder(shell) {
    const form = shell.querySelector('[data-table-reorder-form]');

    if (!form) {
        return;
    }

    const anchor = form.querySelector('input[name="offset"]');
    form.querySelectorAll('input[name="order[]"]').forEach((input) => input.remove());
    shell.querySelectorAll('table tr[data-row-key]').forEach((row) => {
        const input = document.createElement('input');
        input.type = 'hidden';
        input.name = 'order[]';
        input.value = row.dataset.rowKey;
        form.insertBefore(input, anchor);
    });

    form.querySelector('[data-table-reorder-submit]')?.click();
    announce(shell, '已更新順序');
}

function moveRow(row, direction) {
    const unit = rowUnit(row);
    const body = row.parentNode;

    if (direction < 0) {
        let previous = row.previousElementSibling;

        while (previous && previous.classList.contains('cg-table__detail-row')) {
            previous = previous.previousElementSibling;
        }

        if (!previous || !previous.hasAttribute('data-row-key')) {
            return false;
        }

        unit.forEach((element) => body.insertBefore(element, previous));
    } else {
        const after = unit[unit.length - 1].nextElementSibling;

        if (!after || !after.hasAttribute('data-row-key')) {
            return false;
        }

        const afterUnit = rowUnit(after);
        const anchor = afterUnit[afterUnit.length - 1].nextElementSibling;
        unit.forEach((element) => body.insertBefore(element, anchor));
    }

    return true;
}

function restripe(body) {
    let even = false;

    body.querySelectorAll('tr.cg-table__row').forEach((row) => {
        row.classList.toggle('cg-table__row--even', even);
        even = !even;
    });
}

function wireRowReorder(shell) {
    const handles = shell.querySelectorAll('[data-table-row-handle]');

    if (handles.length === 0 || !once(shell, 'RowDrag')) {
        return;
    }

    let dragged = null;

    handles.forEach((handle) => {
        handle.hidden = false;
        handle.addEventListener('dragstart', (event) => {
            dragged = handle.closest('tr');
            dragged.classList.add('is-dragging');
            event.dataTransfer.effectAllowed = 'move';
            event.dataTransfer.setData('text/plain', dragged.dataset.rowKey);
        });
        handle.addEventListener('keydown', (event) => {
            if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') {
                return;
            }

            event.preventDefault();
            const row = handle.closest('tr');

            if (moveRow(row, event.key === 'ArrowUp' ? -1 : 1)) {
                restripe(row.parentNode);
                handle.focus();
                submitRowOrder(shell);
            }
        });
    });

    shell.addEventListener('dragover', (event) => {
        const row = event.target.closest?.('tr[data-row-key]');

        if (dragged && row && row !== dragged && row.parentNode === dragged.parentNode) {
            event.preventDefault();
        }
    });

    shell.addEventListener('drop', (event) => {
        const row = event.target.closest?.('tr[data-row-key]');

        if (!dragged || !row || row === dragged || row.parentNode !== dragged.parentNode) {
            return;
        }

        event.preventDefault();
        const rect = row.getBoundingClientRect();
        const unit = rowUnit(dragged);
        const targetUnit = rowUnit(row);
        const anchor = event.clientY > rect.top + rect.height / 2 ? targetUnit[targetUnit.length - 1].nextElementSibling : row;
        unit.forEach((element) => row.parentNode.insertBefore(element, anchor));
        restripe(row.parentNode);
        submitRowOrder(shell);
    });

    shell.addEventListener('dragend', () => {
        dragged?.classList.remove('is-dragging');
        dragged = null;
    });
}

// ── Linker 導覽 ───────────────────────────────────────────────────────

/** 一般左鍵點擊才攔截；新分頁、下載、外部連結照瀏覽器原本的行為。 */
function interceptable(event, link) {
    if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) {
        return false;
    }

    const href = link.getAttribute('href') || '';

    if (href === '' || href.startsWith('#') || link.hasAttribute('download') || link.hasAttribute('data-table-native')) {
        return false;
    }

    if (link.target && link.target !== '_self') {
        return false;
    }

    return new URL(link.href, window.location.href).origin === window.location.origin;
}

function wireLinkerNavigation(shell) {
    if (!linkerMethod(shell) || !once(shell, 'Linker')) {
        return;
    }

    shell.addEventListener('click', (event) => {
        const link = event.target.closest?.('a[href]');

        if (!link || !shell.contains(link) || link.closest('[data-component="table"]') !== shell || !interceptable(event, link)) {
            return;
        }

        event.preventDefault();
        linkerNavigate(shell, new URL(link.href, window.location.href).search);
    });

    shell.addEventListener('submit', (event) => {
        const form = event.target;

        if (!form.matches?.('form[data-table-state-form]') || form.closest('[data-component="table"]') !== shell) {
            return;
        }

        event.preventDefault();

        const data = new FormData(form);

        if (event.submitter?.name) {
            data.append(event.submitter.name, event.submitter.value);
        }

        linkerNavigate(shell, new URLSearchParams(data).toString());
    });
}

// ── 綁定 ──────────────────────────────────────────────────────────────

function wireShell(shell) {
    if (!wired.has(shell)) {
        wired.add(shell);
    }

    shell.querySelectorAll('[data-table-detail-toggle]').forEach(wireDetail);
    shell.querySelectorAll('[data-table-group-toggle]').forEach(wireGroup);
    shell.querySelectorAll('[data-table-copy]').forEach((button) => wireCopy(shell, button));
    shell.querySelectorAll('[data-table-column-toggle]').forEach((checkbox) => wireColumnToggle(shell, checkbox));
    wireColumnDrag(shell);
    wireRowReorder(shell);
    wireLinkerNavigation(shell);
}

export function bindTables(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    if (root.matches?.('[data-component="table"]')) {
        wireShell(root);
    }

    root.querySelectorAll('[data-component="table"]').forEach(wireShell);
}

document.addEventListener('cg:rendered', (event) => bindTables(event.detail.root));

export default bindTables;
