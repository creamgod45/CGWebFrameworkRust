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

    const input = element.querySelector(':scope > [data-component="slider"]');
    const output = element.querySelector(':scope > .cg-slider__heading > [data-slider-output]');

    if (!input) return;

    const readOnly = input.hasAttribute('data-slider-readonly');
    let committed = input.value;

    const paint = () => {
        const min = Number(input.min);
        const max = Number(input.max);
        const value = Number(input.value);
        const progress = max === min ? 0 : (value - min) / (max - min) * 100;
        const text = (input.dataset.sliderPrefix || '') + input.value + (input.dataset.sliderSuffix || '');

        input.style.setProperty('--cg-slider-progress', Math.max(0, Math.min(100, progress)) + '%');
        input.setAttribute('aria-valuetext', text);
        if (output) output.value = text;
    };

    const blockPointer = (event) => event.preventDefault();
    const blockKeys = (event) => {
        if (['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End', 'PageUp', 'PageDown'].includes(event.key)) {
            event.preventDefault();
        }
    };
    const blockInput = (event) => {
        event.stopImmediatePropagation();
        input.value = committed;
        paint();
    };
    const onInput = paint;
    const onState = () => queueMicrotask(() => {
        committed = input.value;
        paint();
    });

    if (readOnly) {
        input.addEventListener('pointerdown', blockPointer);
        input.addEventListener('keydown', blockKeys);
        input.addEventListener('input', blockInput, true);
    } else {
        input.addEventListener('input', onInput);
        input.addEventListener('change', onInput);
    }
    document.addEventListener('cg:state', onState);
    paint();

    const off = () => {
        input.removeEventListener('pointerdown', blockPointer);
        input.removeEventListener('keydown', blockKeys);
        input.removeEventListener('input', blockInput, true);
        input.removeEventListener('input', onInput);
        input.removeEventListener('change', onInput);
        document.removeEventListener('cg:state', onState);
    };

    wired.set(element, true);
    bindings.add({ element, off });
}

export function bindSliders(root) {
    if (!root || !root.querySelectorAll) return;
    sweep();
    if (root.matches?.('[data-slider]')) wire(root);
    root.querySelectorAll('[data-slider]').forEach(wire);
}

document.addEventListener('cg:rendered', (event) => bindSliders(event.detail.root));

export default bindSliders;
