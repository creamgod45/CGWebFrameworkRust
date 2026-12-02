const wired = new WeakMap();
const bindings = new Set();

function sweep() {
    bindings.forEach((entry) => {
        if (entry.element.isConnected) return;
        entry.off();
        wired.delete(entry.element);
        bindings.delete(entry);
    });
}

function wire(element) {
    if (wired.has(element)) return;

    const inputs = Array.from(element.querySelectorAll(':scope .cg-rating__input'));
    const stars = Array.from(element.querySelectorAll(':scope .cg-rating__star'));
    const output = element.querySelector(':scope .cg-rating__output');
    const clear = element.querySelector(':scope [data-rating-clear]');
    const fallback = element.querySelector(':scope > [data-rating-value]');
    const max = Number(element.dataset.ratingMax) || inputs.length;

    const paint = () => {
        const checked = inputs.find((input) => input.checked);
        const value = checked ? Number(checked.value) : 0;

        stars.forEach((star) => star.classList.toggle('is-filled', Number(star.dataset.ratingStar) <= value));
        if (output) output.value = value + ' / ' + max;
        if (clear) clear.hidden = value === 0;
        if (fallback) fallback.value = checked?.value || '';
    };

    const onChange = paint;
    const onClear = () => {
        const checked = inputs.find((input) => input.checked);
        if (!checked) return;
        checked.checked = false;
        checked.dispatchEvent(new Event('change', { bubbles: true }));
        paint();
        inputs[0]?.focus({ preventScroll: true });
    };
    const onState = () => queueMicrotask(paint);

    inputs.forEach((input) => input.addEventListener('change', onChange));
    clear?.addEventListener('click', onClear);
    document.addEventListener('cg:state', onState);
    paint();

    const off = () => {
        inputs.forEach((input) => input.removeEventListener('change', onChange));
        clear?.removeEventListener('click', onClear);
        document.removeEventListener('cg:state', onState);
    };

    wired.set(element, true);
    bindings.add({ element, off });
}

export function bindRatings(root) {
    if (!root || !root.querySelectorAll) return;
    sweep();
    if (root.matches?.('[data-rating]')) wire(root);
    root.querySelectorAll('[data-rating]').forEach(wire);
}

document.addEventListener('cg:rendered', (event) => bindRatings(event.detail.root));

export default bindRatings;
