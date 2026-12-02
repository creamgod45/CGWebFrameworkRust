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

    const input = element.querySelector(':scope > .cg-combobox__control-wrap > [data-combobox-input]');
    const value = element.querySelector(':scope > [data-combobox-value]');
    const listbox = element.querySelector(':scope > [data-combobox-listbox]');
    const clear = element.querySelector(':scope > .cg-combobox__control-wrap > [data-combobox-clear]');

    if (!input || !value || !listbox) {
        return;
    }

    const options = Array.from(listbox.querySelectorAll(':scope > [role="option"]'));
    const empty = listbox.querySelector(':scope > [data-combobox-empty]');
    const readOnly = element.dataset.comboboxReadonly === 'true';
    let opened = false;
    let active = null;

    const enabledVisible = () => options.filter(
        (option) => !option.hidden && option.getAttribute('aria-disabled') !== 'true'
    );

    const selectedOption = () => options.find((option) => option.dataset.comboboxValue === value.value) || null;

    const paintSelection = () => {
        const selected = selectedOption();

        options.forEach((option) => {
            const matched = option === selected;
            option.setAttribute('aria-selected', matched ? 'true' : 'false');
            option.classList.toggle('is-selected', matched);
        });

        if (document.activeElement !== input || input.value === '' || selected) {
            input.value = selected?.dataset.comboboxLabel || '';
        }

        if (clear) {
            clear.hidden = !selected;
        }

        input.setCustomValidity('');
    };

    const setActive = (option) => {
        active?.classList.remove('is-active');
        active = option;

        if (!active) {
            input.removeAttribute('aria-activedescendant');
            return;
        }

        active.classList.add('is-active');
        input.setAttribute('aria-activedescendant', active.id);
        active.scrollIntoView({ block: 'nearest' });
    };

    const filter = () => {
        const query = input.value.trim().toLocaleLowerCase();
        let visible = 0;

        options.forEach((option) => {
            const matches = query === '' || (option.dataset.comboboxSearch || '').toLocaleLowerCase().includes(query);
            option.hidden = !matches;
            visible += matches ? 1 : 0;
        });

        if (empty) {
            empty.hidden = visible !== 0;
        }

        if (!active || active.hidden || active.getAttribute('aria-disabled') === 'true') {
            setActive(enabledVisible()[0] || null);
        }
    };

    const open = () => {
        if (input.disabled || readOnly) {
            return;
        }

        filter();
        opened = true;
        listbox.hidden = false;
        input.setAttribute('aria-expanded', 'true');
    };

    const close = () => {
        opened = false;
        listbox.hidden = true;
        input.setAttribute('aria-expanded', 'false');
        setActive(null);
    };

    const emitValue = () => {
        value.dispatchEvent(new Event('input', { bubbles: true }));
        value.dispatchEvent(new Event('change', { bubbles: true }));
    };

    const choose = (option) => {
        if (!option || option.hidden || option.getAttribute('aria-disabled') === 'true') {
            return;
        }

        value.value = option.dataset.comboboxValue;
        input.value = option.dataset.comboboxLabel;
        paintSelection();
        emitValue();
        close();
        input.focus({ preventScroll: true });
    };

    const clearSelection = () => {
        value.value = '';
        input.value = '';
        paintSelection();
        emitValue();
    };

    const onInput = () => {
        const selected = selectedOption();

        if (selected && input.value !== selected.dataset.comboboxLabel) {
            value.value = '';
            emitValue();
        }

        input.setCustomValidity(input.required && value.value === '' && input.value !== ''
            ? '請從清單選擇一個選項。'
            : '');
        open();
    };

    const onKeydown = (event) => {
        if (input.disabled || readOnly) {
            return;
        }

        if (event.key === 'Escape') {
            if (opened) {
                event.preventDefault();
                close();
            }
            return;
        }

        if (event.key === 'Enter' && opened) {
            event.preventDefault();
            choose(active);
            return;
        }

        if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) {
            return;
        }

        event.preventDefault();
        open();
        const candidates = enabledVisible();

        if (!candidates.length) {
            return;
        }

        const current = candidates.indexOf(active);
        const index = event.key === 'Home'
            ? 0
            : event.key === 'End'
                ? candidates.length - 1
                : event.key === 'ArrowDown'
                    ? (current + 1 + candidates.length) % candidates.length
                    : (current - 1 + candidates.length) % candidates.length;

        setActive(candidates[index]);
    };

    const onClick = (event) => {
        const option = event.target.closest('[role="option"]');

        if (option && option.closest('[data-combobox]') === element) {
            choose(option);
            return;
        }

        if (event.target.closest('[data-combobox-clear]')) {
            clearSelection();
            input.focus({ preventScroll: true });
        }
    };

    const onMouseDown = (event) => {
        if (event.target.closest('[role="option"]')) {
            event.preventDefault();
        }
    };

    const onDocumentClick = (event) => {
        if (opened && !element.contains(event.target)) {
            close();
        }
    };

    const onFocusOut = () => setTimeout(() => {
        if (!element.contains(document.activeElement)) {
            paintSelection();
            close();
        }
    }, 0);

    const onState = () => queueMicrotask(paintSelection);

    input.addEventListener('input', onInput);
    input.addEventListener('click', open);
    input.addEventListener('keydown', onKeydown);
    value.addEventListener('input', paintSelection);
    element.addEventListener('click', onClick);
    element.addEventListener('mousedown', onMouseDown);
    element.addEventListener('focusout', onFocusOut);
    document.addEventListener('click', onDocumentClick);
    document.addEventListener('cg:state', onState);

    const off = () => {
        input.removeEventListener('input', onInput);
        input.removeEventListener('click', open);
        input.removeEventListener('keydown', onKeydown);
        value.removeEventListener('input', paintSelection);
        element.removeEventListener('click', onClick);
        element.removeEventListener('mousedown', onMouseDown);
        element.removeEventListener('focusout', onFocusOut);
        document.removeEventListener('click', onDocumentClick);
        document.removeEventListener('cg:state', onState);
    };

    paintSelection();
    wired.set(element, true);
    bindings.add({ element, off });
}

export function bindComboboxes(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    sweep();

    if (root.matches?.('[data-combobox]')) {
        wire(root);
    }

    root.querySelectorAll('[data-combobox]').forEach(wire);
}

document.addEventListener('cg:rendered', (event) => bindComboboxes(event.detail.root));

export default bindComboboxes;
