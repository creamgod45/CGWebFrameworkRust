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

    const control = element.querySelector(':scope .cg-color-picker__control');
    const text = element.querySelector(':scope [data-color-text]');
    const hidden = element.querySelector(':scope [data-color-value]');
    const presets = Array.from(element.querySelectorAll(':scope [data-color-preset]'));

    if (!control || !hidden) return;

    const normalize = (value) => element.dataset.colorUppercase === 'true'
        ? value.toUpperCase()
        : value.toLowerCase();

    const paint = () => {
        if (!/^#[0-9a-f]{6}$/i.test(hidden.value)) return;
        const value = normalize(hidden.value);
        hidden.value = value;
        control.value = value.toLowerCase();
        if (text && document.activeElement !== text) text.value = value;
        presets.forEach((preset) => preset.classList.toggle(
            'is-selected',
            preset.dataset.colorPreset.toLowerCase() === value.toLowerCase()
        ));
    };

    const emit = () => {
        hidden.dispatchEvent(new Event('input', { bubbles: true }));
        hidden.dispatchEvent(new Event('change', { bubbles: true }));
    };

    const onControl = () => {
        hidden.value = normalize(control.value);
        emit();
        paint();
    };

    const onText = () => {
        const value = text.value.trim();
        const valid = /^#[0-9a-f]{6}$/i.test(value);
        text.setAttribute('aria-invalid', valid ? 'false' : 'true');

        if (!valid) return;
        hidden.value = normalize(value);
        text.value = hidden.value;
        emit();
        paint();
    };

    const onClick = (event) => {
        const preset = event.target.closest('[data-color-preset]');
        if (!preset || preset.disabled) return;
        hidden.value = normalize(preset.dataset.colorPreset);
        emit();
        paint();
    };

    const onState = () => queueMicrotask(paint);

    control.addEventListener('input', onControl);
    control.addEventListener('change', onControl);
    hidden.addEventListener('input', paint);
    text?.addEventListener('input', onText);
    element.addEventListener('click', onClick);
    document.addEventListener('cg:state', onState);
    paint();

    const off = () => {
        control.removeEventListener('input', onControl);
        control.removeEventListener('change', onControl);
        hidden.removeEventListener('input', paint);
        text?.removeEventListener('input', onText);
        element.removeEventListener('click', onClick);
        document.removeEventListener('cg:state', onState);
    };

    wired.set(element, true);
    bindings.add({ element, off });
}

export function bindColorPickers(root) {
    if (!root || !root.querySelectorAll) return;
    sweep();
    if (root.matches?.('[data-color-picker]')) wire(root);
    root.querySelectorAll('[data-color-picker]').forEach(wire);
}

document.addEventListener('cg:rendered', (event) => bindColorPickers(event.detail.root));

export default bindColorPickers;
