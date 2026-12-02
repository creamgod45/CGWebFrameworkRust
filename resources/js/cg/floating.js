import state from './state.js';
import { permit } from './renderObject.js';

const wired = new WeakMap();
const bindings = new Set();
const VIEWPORT_GAP = 8;

function coordinates(trigger, panel, placement, align, offset) {
    const target = trigger.getBoundingClientRect();
    const floating = panel.getBoundingClientRect();
    const spaces = {
        top: target.top,
        right: window.innerWidth - target.right,
        bottom: window.innerHeight - target.bottom,
        left: target.left,
    };
    const needed = ['top', 'bottom'].includes(placement) ? floating.height + offset : floating.width + offset;
    const opposite = { top: 'bottom', right: 'left', bottom: 'top', left: 'right' };
    const actual = spaces[placement] < needed && spaces[opposite[placement]] > spaces[placement]
        ? opposite[placement]
        : placement;
    let top = target.bottom + offset;
    let left = target.left;

    if (actual === 'top') {
        top = target.top - floating.height - offset;
    } else if (actual === 'left') {
        left = target.left - floating.width - offset;
        top = target.top;
    } else if (actual === 'right') {
        left = target.right + offset;
        top = target.top;
    }

    if (['top', 'bottom'].includes(actual)) {
        left = align === 'end'
            ? target.right - floating.width
            : align === 'center'
                ? target.left + (target.width - floating.width) / 2
                : target.left;
    } else {
        top = align === 'end'
            ? target.bottom - floating.height
            : align === 'center'
                ? target.top + (target.height - floating.height) / 2
                : target.top;
    }

    return {
        placement: actual,
        top: Math.max(VIEWPORT_GAP, Math.min(top, window.innerHeight - floating.height - VIEWPORT_GAP)),
        left: Math.max(VIEWPORT_GAP, Math.min(left, window.innerWidth - floating.width - VIEWPORT_GAP)),
    };
}

function wire(element) {
    if (wired.has(element)) {
        return;
    }

    const kind = element.dataset.floating;
    const trigger = element.querySelector(':scope > [data-floating-trigger]');
    const panel = element.querySelector(':scope > [data-floating-panel]');

    if (!trigger || !panel || !['tooltip', 'popover'].includes(kind)) {
        return;
    }

    const placement = element.dataset.floatingPlacement || (kind === 'tooltip' ? 'top' : 'bottom');
    const align = element.dataset.floatingAlign || 'center';
    const offset = Math.max(0, Number(element.dataset.floatingOffset) || 0);
    let opened = !panel.hidden;
    let showTimer = null;
    let hideTimer = null;

    const position = () => {
        if (panel.hidden) {
            return;
        }

        const point = coordinates(trigger, panel, placement, align, offset);
        panel.style.top = point.top + 'px';
        panel.style.left = point.left + 'px';
        panel.dataset.placement = point.placement;
    };

    const focusPanel = () => {
        const content = panel.querySelector('.cg-popover__content');
        const focusable = content?.querySelector(
            'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), '
            + 'textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'
        );

        (focusable || panel.querySelector('[data-floating-close]') || panel)
            .focus({ preventScroll: true });
    };

    const paint = (open) => {
        opened = Boolean(open);
        panel.hidden = !opened;

        if (kind === 'popover') {
            trigger.setAttribute('aria-expanded', opened ? 'true' : 'false');
        }

        element.classList.toggle('is-open', opened);

        if (opened) {
            position();
        }
    };

    let setOpen = paint;
    let unsubscribe = () => {};

    if (kind === 'popover') {
        const read = permit(element, 'state:read');
        const write = permit(element, 'state:write');

        if (!read.ok) {
            return;
        }

        const store = state.scope(read.name);
        const key = element.dataset.floatingState;
        const initial = element.dataset.floatingOpen === 'true';

        setOpen = (open) => write.ok ? store.set(key, Boolean(open)) : paint(open);

        if (!store.has(key)) {
            store.set(key, initial);
        }

        paint(store.get(key));
        unsubscribe = store.subscribe(key, paint);
    }

    const openTooltip = () => {
        clearTimeout(hideTimer);
        showTimer = setTimeout(() => paint(true), Math.max(0, Number(element.dataset.floatingDelay) || 0));
    };
    const closeTooltip = () => {
        clearTimeout(showTimer);
        hideTimer = setTimeout(() => paint(false), 80);
    };
    const onMouseEnter = () => kind === 'tooltip' && openTooltip();
    const onMouseLeave = () => kind === 'tooltip' && closeTooltip();
    const onFocusIn = () => kind === 'tooltip' && openTooltip();
    const onFocusOut = (event) => {
        if (kind === 'tooltip' && !element.contains(event.relatedTarget)) {
            closeTooltip();
        }
    };
    const onClick = (event) => {
        if (kind !== 'popover') {
            return;
        }

        const close = event.target.closest('[data-floating-close]');

        if (close && close.closest('[data-floating]') === element) {
            event.preventDefault();
            setOpen(false);
            trigger.focus({ preventScroll: true });
        } else if (event.target.closest('[data-floating-trigger]') === trigger) {
            const next = !opened;

            setOpen(next);

            if (next) {
                queueMicrotask(focusPanel);
            }
        }
    };
    const onDocumentClick = (event) => {
        if (kind === 'popover' && opened && !element.contains(event.target)) {
            setOpen(false);
        }
    };
    const onKeydown = (event) => {
        if (event.key !== 'Escape' || !opened) {
            return;
        }

        event.preventDefault();
        kind === 'popover' ? setOpen(false) : paint(false);
        trigger.focus({ preventScroll: true });
    };

    element.addEventListener('mouseenter', onMouseEnter);
    element.addEventListener('mouseleave', onMouseLeave);
    element.addEventListener('focusin', onFocusIn);
    element.addEventListener('focusout', onFocusOut);
    element.addEventListener('click', onClick);
    document.addEventListener('click', onDocumentClick);
    document.addEventListener('keydown', onKeydown);
    window.addEventListener('resize', position);
    window.addEventListener('scroll', position, true);

    const off = () => {
        clearTimeout(showTimer);
        clearTimeout(hideTimer);
        unsubscribe();
        element.removeEventListener('mouseenter', onMouseEnter);
        element.removeEventListener('mouseleave', onMouseLeave);
        element.removeEventListener('focusin', onFocusIn);
        element.removeEventListener('focusout', onFocusOut);
        element.removeEventListener('click', onClick);
        document.removeEventListener('click', onDocumentClick);
        document.removeEventListener('keydown', onKeydown);
        window.removeEventListener('resize', position);
        window.removeEventListener('scroll', position, true);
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

export function bindFloating(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    sweep();

    if (root.matches?.('[data-floating]')) {
        wire(root);
    }

    root.querySelectorAll('[data-floating]').forEach((element) => wire(element));
}

document.addEventListener('cg:rendered', (event) => bindFloating(event.detail.root));

export default bindFloating;
