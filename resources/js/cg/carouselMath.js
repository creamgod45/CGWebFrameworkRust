/** Resolve a carousel move without leaking DOM concerns into the state calculation. */
export function carouselIndex(current, length, delta, loop = true) {
    if (!Number.isInteger(length) || length < 1) {
        return -1;
    }

    const safeCurrent = Number.isInteger(current) && current >= 0 && current < length ? current : 0;
    const requested = safeCurrent + delta;

    if (loop) {
        return ((requested % length) + length) % length;
    }

    return Math.min(length - 1, Math.max(0, requested));
}

export default carouselIndex;
