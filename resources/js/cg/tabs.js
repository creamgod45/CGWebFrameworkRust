import state from './state.js';
import { permit } from './renderObject.js';

/** 可存進 renderBlade state 的 ARIA tabs；同時處理 roving tabindex 與鍵盤導覽。 */
const wired = new WeakMap();
const bindings = new Set();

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

function wire(element) {
    if (wired.has(element)) {
        return;
    }

    const key = (element.dataset.tabs || '').trim();
    const read = permit(element, 'state:read');
    const write = permit(element, 'state:write');

    if (!key || !read.ok) {
        return;
    }

    const store = state.scope(read.name);
    const tabs = Array.from(element.querySelectorAll(':scope > .cg-tabs__list > [role="tab"]'));
    const panels = Array.from(element.querySelectorAll(':scope > .cg-tabs__panels > [role="tabpanel"]'));
    const enabled = () => tabs.filter((tab) => !tab.disabled);
    const values = () => enabled().map((tab) => tab.dataset.tabValue);
    const fallback = element.dataset.tabsActive || values()[0];

    const paint = (requested) => {
        const active = values().includes(String(requested)) ? String(requested) : fallback;

        tabs.forEach((tab) => {
            const selected = tab.dataset.tabValue === active;
            tab.setAttribute('aria-selected', selected ? 'true' : 'false');
            tab.tabIndex = selected ? 0 : -1;
            tab.classList.toggle('is-active', selected);
        });

        panels.forEach((panel) => {
            panel.hidden = panel.dataset.tabPanel !== active;
        });
    };

    const activate = (tab, focus = false) => {
        if (!tab || tab.disabled) {
            return;
        }

        if (write.ok) {
            store.set(key, tab.dataset.tabValue);
        } else {
            paint(tab.dataset.tabValue);
        }

        if (focus) {
            tab.focus();
        }
    };

    const onClick = (event) => {
        const tab = event.target.closest('[role="tab"]');

        if (tab && element.contains(tab)) {
            activate(tab);
        }
    };

    const onKeydown = (event) => {
        const current = event.target.closest('[role="tab"]');

        if (!current || !element.contains(current)) {
            return;
        }

        if (event.key === 'Enter' || event.key === ' ') {
            event.preventDefault();
            activate(current, true);
            return;
        }

        const vertical = element.classList.contains('cg-tabs--vertical');
        const previousKey = vertical ? 'ArrowUp' : 'ArrowLeft';
        const nextKey = vertical ? 'ArrowDown' : 'ArrowRight';

        if (![previousKey, nextKey, 'Home', 'End'].includes(event.key)) {
            return;
        }

        event.preventDefault();
        const candidates = enabled();
        const currentIndex = candidates.indexOf(current);
        const target = event.key === 'Home'
            ? candidates[0]
            : event.key === 'End'
                ? candidates[candidates.length - 1]
                : candidates[(currentIndex + (event.key === nextKey ? 1 : -1) + candidates.length) % candidates.length];

        if (element.dataset.tabsActivation === 'manual') {
            target?.focus();
        } else {
            activate(target, true);
        }
    };

    element.addEventListener('click', onClick);
    element.addEventListener('keydown', onKeydown);

    if (!store.has(key) && fallback !== undefined) {
        store.set(key, fallback);
    } else {
        paint(store.get(key));
    }

    const unsubscribe = store.subscribe(key, paint);
    const off = () => {
        element.removeEventListener('click', onClick);
        element.removeEventListener('keydown', onKeydown);
        unsubscribe();
    };

    wired.set(element, true);
    bindings.add({ element, off });
}

export function bindTabs(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    sweep();

    if (root.matches?.('[data-tabs]')) {
        wire(root);
    }

    root.querySelectorAll('[data-tabs]').forEach((element) => wire(element));
}

document.addEventListener('cg:rendered', (event) => bindTabs(event.detail.root));

export default bindTabs;
