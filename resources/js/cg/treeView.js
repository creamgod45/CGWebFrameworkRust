import state from './state.js';
import { permit } from './renderObject.js';

/** ARIA TreeView：狀態留在既有 memory store，DOM 只負責顯示與鍵盤互動。 */
const wired = new WeakMap();
const bindings = new Set();

function parseJson(value, fallback) {
    try {
        return JSON.parse(value);
    } catch (error) {
        return fallback;
    }
}

function directGroup(item) {
    return Array.from(item.children).find((child) => child.matches?.('[data-tree-group]')) || null;
}

function parentItem(item) {
    return item.parentElement?.closest('[role="treeitem"]') || null;
}

function wire(element) {
    if (wired.has(element)) {
        return;
    }

    const read = permit(element, 'state:read');
    const write = permit(element, 'state:write');

    if (!read.ok) {
        return;
    }

    const store = state.scope(read.name);
    const selectionKey = element.dataset.treeSelectionKey;
    const expandedKey = element.dataset.treeExpandedKey;
    const mode = element.dataset.treeSelection || 'single';
    const items = Array.from(element.querySelectorAll('[role="treeitem"][data-tree-item]'));
    const branchKeys = items.filter((item) => directGroup(item)).map((item) => item.dataset.treeItem);
    const initialSelected = parseJson(element.dataset.treeSelected, mode === 'multiple' ? [] : null);
    const initialExpanded = parseJson(element.dataset.treeExpanded, []);

    const visibleItems = () => items.filter((item) => !item.closest('[data-tree-group][hidden]'));
    const enabledItems = () => visibleItems().filter((item) => item.getAttribute('aria-disabled') !== 'true');

    const focusItem = (item) => {
        if (!item) {
            return;
        }

        items.forEach((candidate) => {
            candidate.tabIndex = candidate === item ? 0 : -1;
        });
        item.focus();
    };

    const paintExpanded = (requested) => {
        const expanded = Array.isArray(requested)
            ? requested.map(String).filter((key) => branchKeys.includes(key))
            : [];

        items.forEach((item) => {
            const group = directGroup(item);

            if (!group) {
                return;
            }

            const open = expanded.includes(item.dataset.treeItem);
            item.setAttribute('aria-expanded', open ? 'true' : 'false');
            item.classList.toggle('is-expanded', open);
            group.hidden = !open;
        });
    };

    const paintSelected = (requested) => {
        const selected = mode === 'multiple'
            ? (Array.isArray(requested) ? requested.map(String) : [])
            : [requested === null || requested === undefined ? '' : String(requested)];

        items.forEach((item) => {
            if (mode === 'none') {
                item.removeAttribute('aria-selected');
                item.classList.remove('is-selected');
                return;
            }

            const active = selected.includes(item.dataset.treeItem);
            item.setAttribute('aria-selected', active ? 'true' : 'false');
            item.classList.toggle('is-selected', active);
        });
    };

    const setExpanded = (key, open) => {
        const current = Array.isArray(store.get(expandedKey)) ? store.get(expandedKey).map(String) : [];
        const next = open
            ? Array.from(new Set([...current, key]))
            : current.filter((candidate) => candidate !== key);

        if (write.ok) {
            store.set(expandedKey, next);
        } else {
            paintExpanded(next);
        }
    };

    const select = (item) => {
        if (!item || mode === 'none' || item.getAttribute('aria-disabled') === 'true') {
            return;
        }

        const key = item.dataset.treeItem;
        let next = key;

        if (mode === 'multiple') {
            const current = Array.isArray(store.get(selectionKey)) ? store.get(selectionKey).map(String) : [];
            next = current.includes(key)
                ? current.filter((candidate) => candidate !== key)
                : [...current, key];
        }

        if (write.ok) {
            store.set(selectionKey, next);
        } else {
            paintSelected(next);
        }
    };

    const onClick = (event) => {
        const item = event.target.closest('[role="treeitem"]');

        if (!item || !element.contains(item)) {
            return;
        }

        if (item.getAttribute('aria-disabled') === 'true') {
            event.preventDefault();
            return;
        }

        const toggle = event.target.closest('[data-tree-toggle]');

        if (toggle) {
            const open = item.getAttribute('aria-expanded') === 'true';
            setExpanded(item.dataset.treeItem, !open);
            focusItem(item);
            return;
        }

        if (event.target.closest('[data-tree-row]')) {
            select(item);
            focusItem(item);
        }
    };

    let typeahead = '';
    let typeaheadTimer = null;

    const onKeydown = (event) => {
        const current = event.target.closest('[role="treeitem"]');

        if (!current || !element.contains(current)) {
            return;
        }

        // Toggle 本身是原生 button；Enter/Space 留給瀏覽器產生 click，避免同時選取 node。
        if (event.target.closest('[data-tree-toggle]')) {
            return;
        }

        const visible = enabledItems();
        const index = visible.indexOf(current);
        const group = directGroup(current);
        let target = null;

        if (event.key === 'ArrowDown') {
            target = visible[Math.min(index + 1, visible.length - 1)];
        } else if (event.key === 'ArrowUp') {
            target = visible[Math.max(index - 1, 0)];
        } else if (event.key === 'Home') {
            target = visible[0];
        } else if (event.key === 'End') {
            target = visible[visible.length - 1];
        } else if (event.key === 'ArrowRight' && group) {
            if (current.getAttribute('aria-expanded') !== 'true') {
                setExpanded(current.dataset.treeItem, true);
            } else {
                target = Array.from(group.children).find((child) => child.matches?.('[role="treeitem"]'));
            }
        } else if (event.key === 'ArrowLeft') {
            if (group && current.getAttribute('aria-expanded') === 'true') {
                setExpanded(current.dataset.treeItem, false);
            } else {
                target = parentItem(current);
            }
        } else if (event.key === '*') {
            const parent = parentItem(current);
            const siblings = parent ? directGroup(parent)?.children : element.querySelector('[role="tree"]')?.children;
            Array.from(siblings || []).forEach((sibling) => {
                if (sibling.matches?.('[role="treeitem"]') && directGroup(sibling)) {
                    setExpanded(sibling.dataset.treeItem, true);
                }
            });
        } else if (event.key === ' ') {
            select(current);
        } else if (event.key === 'Enter') {
            const link = current.querySelector(':scope > [data-tree-row] [data-tree-link]');
            link ? link.click() : select(current);
        } else if (event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
            clearTimeout(typeaheadTimer);
            typeahead += event.key.toLocaleLowerCase();
            typeaheadTimer = setTimeout(() => { typeahead = ''; }, 500);
            const ordered = [...visible.slice(index + 1), ...visible.slice(0, index + 1)];
            target = ordered.find((item) => {
                const label = item.querySelector(':scope > [data-tree-row] .cg-tree__label');

                return label?.textContent.trim().toLocaleLowerCase().startsWith(typeahead);
            });
        } else {
            return;
        }

        event.preventDefault();
        focusItem(target);
    };

    element.addEventListener('click', onClick);
    element.addEventListener('keydown', onKeydown);

    if (!store.has(expandedKey)) {
        store.set(expandedKey, initialExpanded);
    } else {
        paintExpanded(store.get(expandedKey));
    }

    if (mode !== 'none') {
        if (!store.has(selectionKey)) {
            store.set(selectionKey, initialSelected);
        } else {
            paintSelected(store.get(selectionKey));
        }
    }

    const offExpanded = store.subscribe(expandedKey, paintExpanded);
    const offSelected = mode === 'none' ? () => {} : store.subscribe(selectionKey, paintSelected);
    const off = () => {
        element.removeEventListener('click', onClick);
        element.removeEventListener('keydown', onKeydown);
        clearTimeout(typeaheadTimer);
        offExpanded();
        offSelected();
    };

    wired.set(element, true);
    bindings.add({ element, off });
}

function sweep() {
    bindings.forEach((entry) => {
        if (entry.element.isConnected) {
            return;
        }

        entry.off();
        wired.delete(entry.element);
        bindings.delete(entry);
    });
}

export function bindTreeViews(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    sweep();

    if (root.matches?.('[data-tree]')) {
        wire(root);
    }

    root.querySelectorAll('[data-tree]').forEach((element) => wire(element));
}

document.addEventListener('cg:rendered', (event) => bindTreeViews(event.detail.root));

export default bindTreeViews;
