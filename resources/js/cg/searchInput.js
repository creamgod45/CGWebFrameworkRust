const wired = new WeakSet();

function wire(element) {
    if (wired.has(element)) {
        return;
    }

    const input = element.querySelector(':scope > .cg-search-input__field > [data-component="search-input"]');
    const clear = element.querySelector(':scope > .cg-search-input__field > [data-search-clear]');

    if (!input) {
        return;
    }

    const paint = () => {
        if (clear) {
            clear.hidden = input.value === '';
        }
    };

    const onClear = () => {
        input.value = '';
        input.dispatchEvent(new Event('input', { bubbles: true }));
        input.dispatchEvent(new Event('change', { bubbles: true }));
        input.focus({ preventScroll: true });
        paint();
    };

    input.addEventListener('input', paint);
    input.addEventListener('search', paint);
    clear?.addEventListener('click', onClear);
    paint();
    wired.add(element);
}

export function bindSearchInputs(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    if (root.matches?.('[data-search-input]')) {
        wire(root);
    }

    root.querySelectorAll('[data-search-input]').forEach(wire);
}

document.addEventListener('cg:rendered', (event) => bindSearchInputs(event.detail.root));

export default bindSearchInputs;
