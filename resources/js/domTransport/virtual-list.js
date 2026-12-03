export function computeVirtualWindow({ totalItems, scrollTop, viewportHeight, rowHeight, maxLiveItems, overscanViewports }) {
    for (const [name, value] of Object.entries({ totalItems, scrollTop, viewportHeight, rowHeight, maxLiveItems, overscanViewports })) {
        if (!Number.isFinite(value) || value < 0) throw new TypeError(`${name} must be a non-negative number.`);
    }
    if (rowHeight < 1 || maxLiveItems < 1) throw new TypeError('rowHeight and maxLiveItems must be positive.');

    const visibleItems = Math.max(1, Math.ceil(viewportHeight / rowHeight));
    const overscanItems = Math.ceil(visibleItems * overscanViewports);
    const windowSize = Math.min(maxLiveItems, totalItems, visibleItems + (overscanItems * 2));
    const requestedStart = Math.max(0, Math.floor(scrollTop / rowHeight) - overscanItems);
    const start = Math.min(requestedStart, Math.max(0, totalItems - windowSize));
    const end = Math.min(totalItems, start + windowSize);

    return { start, end, topSpacer: start * rowHeight, bottomSpacer: Math.max(0, (totalItems - end) * rowHeight) };
}
