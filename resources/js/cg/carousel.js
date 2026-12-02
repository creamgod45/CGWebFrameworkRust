import state from './state.js';
import { permit } from './renderObject.js';
import { carouselIndex } from './carouselMath.js';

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

    const key = (element.dataset.carousel || '').trim();
    const read = permit(element, 'state:read');
    const write = permit(element, 'state:write');

    if (!key || !read.ok) {
        return;
    }

    const store = state.scope(read.name);
    const slides = Array.from(element.querySelectorAll(':scope > [data-carousel-live] > [data-carousel-slide]'));
    const indicators = Array.from(element.querySelectorAll(':scope > .cg-carousel__indicators > [data-carousel-to]'));
    const previous = element.querySelector(':scope > [data-carousel-previous]');
    const next = element.querySelector(':scope > [data-carousel-next]');
    const pause = element.querySelector(':scope > [data-carousel-pause]');
    const live = element.querySelector(':scope > [data-carousel-live]');
    const values = slides.map((slide) => slide.dataset.carouselSlide);
    const fallback = values.includes(element.dataset.carouselActive) ? element.dataset.carouselActive : values[0];
    const shouldLoop = element.dataset.carouselLoop === 'true';
    const interval = Number.parseInt(element.dataset.carouselAutoplay || '0', 10);
    const reducedMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)');
    let timer = null;
    let userPaused = false;
    let pointerInside = false;
    let focusInside = false;

    if (!slides.length || !fallback) {
        return;
    }

    const activeIndex = () => Math.max(0, values.indexOf(String(store.get(key, fallback))));

    const paint = (requested) => {
        const active = values.includes(String(requested)) ? String(requested) : fallback;
        const index = values.indexOf(active);

        element.dataset.carouselActive = active;
        slides.forEach((slide) => {
            const selected = slide.dataset.carouselSlide === active;
            slide.hidden = !selected;
            slide.classList.toggle('is-active', selected);
        });
        indicators.forEach((indicator) => {
            const selected = indicator.dataset.carouselTo === active;
            indicator.classList.toggle('is-active', selected);
            indicator.toggleAttribute('aria-current', selected);
        });

        if (!shouldLoop) {
            if (previous) previous.disabled = index === 0;
            if (next) next.disabled = index === values.length - 1;
        }
    };

    const activate = (value) => {
        if (!values.includes(String(value))) {
            return;
        }

        if (write.ok) {
            store.set(key, String(value));
        } else {
            paint(value);
        }
    };

    const move = (delta) => {
        const index = carouselIndex(activeIndex(), values.length, delta, shouldLoop);

        if (index >= 0) {
            activate(values[index]);
        }
    };

    const shouldPlay = () => interval >= 2000
        && !userPaused
        && !pointerInside
        && !focusInside
        && !document.hidden
        && !reducedMotion?.matches;

    const syncTimer = () => {
        if (timer !== null) {
            window.clearInterval(timer);
            timer = null;
        }

        if (shouldPlay()) {
            timer = window.setInterval(() => move(1), interval);
        }

        if (live) {
            live.setAttribute('aria-live', timer === null ? 'polite' : 'off');
        }

        if (pause) {
            const label = userPaused ? pause.dataset.carouselPlayLabel : pause.dataset.carouselPauseLabel;
            pause.setAttribute('aria-label', label || '');
            pause.setAttribute('aria-pressed', userPaused ? 'true' : 'false');
            const icon = pause.querySelector('[data-carousel-pause-icon]');
            if (icon) icon.textContent = userPaused ? '▶' : 'Ⅱ';
        }
    };

    const onClick = (event) => {
        const target = event.target.closest('button');

        if (!target || !element.contains(target)) {
            return;
        }

        if (target.matches('[data-carousel-previous]')) move(-1);
        if (target.matches('[data-carousel-next]')) move(1);
        if (target.matches('[data-carousel-to]')) activate(target.dataset.carouselTo);
        if (target.matches('[data-carousel-pause]')) {
            userPaused = !userPaused;
            syncTimer();
        }
    };

    const onKeydown = (event) => {
        if (event.target.closest('video, audio, input, textarea, select')) {
            return;
        }

        const movement = {
            ArrowLeft: -1,
            ArrowRight: 1,
            Home: -Infinity,
            End: Infinity,
        }[event.key];

        if (movement === undefined) {
            return;
        }

        event.preventDefault();

        if (movement === -Infinity) activate(values[0]);
        else if (movement === Infinity) activate(values[values.length - 1]);
        else move(movement);
    };

    const onPointerEnter = () => {
        pointerInside = true;
        syncTimer();
    };
    const onPointerLeave = () => {
        pointerInside = false;
        syncTimer();
    };
    const onFocusIn = () => {
        focusInside = true;
        syncTimer();
    };
    const onFocusOut = (event) => {
        if (!event.relatedTarget || !element.contains(event.relatedTarget)) {
            focusInside = false;
            syncTimer();
        }
    };
    const onVisibility = () => syncTimer();
    const onMotion = () => syncTimer();

    element.addEventListener('click', onClick);
    element.addEventListener('keydown', onKeydown);
    element.addEventListener('pointerenter', onPointerEnter);
    element.addEventListener('pointerleave', onPointerLeave);
    element.addEventListener('focusin', onFocusIn);
    element.addEventListener('focusout', onFocusOut);
    document.addEventListener('visibilitychange', onVisibility);
    reducedMotion?.addEventListener('change', onMotion);

    const unsubscribe = store.subscribe(key, paint);

    if (!store.has(key)) {
        store.set(key, fallback);
    } else {
        paint(store.get(key));
    }

    syncTimer();

    const off = () => {
        if (timer !== null) window.clearInterval(timer);
        element.removeEventListener('click', onClick);
        element.removeEventListener('keydown', onKeydown);
        element.removeEventListener('pointerenter', onPointerEnter);
        element.removeEventListener('pointerleave', onPointerLeave);
        element.removeEventListener('focusin', onFocusIn);
        element.removeEventListener('focusout', onFocusOut);
        document.removeEventListener('visibilitychange', onVisibility);
        reducedMotion?.removeEventListener('change', onMotion);
        unsubscribe();
    };

    wired.set(element, true);
    bindings.add({ element, off });
}

export function bindCarousels(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    sweep();

    if (root.matches?.('[data-carousel]')) {
        wire(root);
    }

    root.querySelectorAll('[data-carousel]').forEach((element) => wire(element));
}

document.addEventListener('cg:rendered', (event) => bindCarousels(event.detail.root));

export default bindCarousels;
