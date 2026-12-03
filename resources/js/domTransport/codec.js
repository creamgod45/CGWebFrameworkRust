import dictionary from './dictionary.json' with { type: 'json' };

export const NODE = Object.freeze({
    ELEMENT: 0,
    TEXT: 1,
    COMMENT: 2,
    POINTER: 3,
});

const SVG_NAMESPACE = 'http://www.w3.org/2000/svg';

export function validateFlat(flat, { allowPointers = false } = {}) {
    if (
        !Array.isArray(flat)
        || flat.length < 3
        || flat[0] !== dictionary.version
        || !Number.isInteger(flat[1])
        || flat[1] < 0
        || ![0, 1].includes(flat[2])
    ) {
        return false;
    }

    let index = 3;
    let pendingNodes = flat[1];

    while (pendingNodes > 0 && index < flat.length) {
        pendingNodes--;
        const marker = flat[index++];

        if (marker === NODE.TEXT || marker === NODE.COMMENT) {
            if (typeof flat[index++] !== 'string') return false;
            continue;
        }

        if (marker === NODE.POINTER) {
            if (!allowPointers || typeof flat[index++] !== 'string') return false;
            continue;
        }

        if (marker !== NODE.ELEMENT) return false;
        const tag = flat[index++];
        const attributeCount = flat[index++];
        if (!isToken(tag) || !Number.isInteger(attributeCount) || attributeCount < 0) return false;

        for (let attribute = 0; attribute < attributeCount; attribute++) {
            if (!isToken(flat[index++]) || typeof flat[index++] !== 'string') return false;
        }

        const childCount = flat[index++];
        if (!Number.isInteger(childCount) || childCount < 0) return false;
        pendingNodes += childCount;
    }

    return pendingNodes === 0 && index === flat.length;
}

export function buildFlatFragment(flat, document, { allowPointers = false } = {}) {
    if (!validateFlat(flat, { allowPointers })) {
        throw new TypeError('Invalid flat DOM payload.');
    }

    const fragment = document.createDocumentFragment();
    const pointers = new Map();
    const frames = [{
        parent: fragment,
        remaining: flat[1],
        namespace: flat[2] === 1 ? SVG_NAMESPACE : null,
    }];
    let index = 3;

    while (frames.length > 0) {
        const frame = frames.at(-1);
        if (frame.remaining === 0) {
            frames.pop();
            continue;
        }

        frame.remaining--;
        const marker = flat[index++];

        if (marker === NODE.TEXT) {
            frame.parent.append(document.createTextNode(flat[index++]));
            continue;
        }

        if (marker === NODE.COMMENT) {
            frame.parent.append(document.createComment(flat[index++]));
            continue;
        }

        if (marker === NODE.POINTER) {
            const chunkId = flat[index++];
            const placeholder = document.createElement('span');
            placeholder.dataset.domChunk = chunkId;
            placeholder.style.display = 'contents';
            frame.parent.append(placeholder);
            pointers.set(chunkId, placeholder);
            continue;
        }

        const tag = resolveToken(flat[index++], dictionary.tags, 'tag');
        const namespace = tag === 'svg' || frame.namespace === SVG_NAMESPACE
            ? SVG_NAMESPACE
            : null;
        const element = namespace
            ? document.createElementNS(SVG_NAMESPACE, tag)
            : document.createElement(tag);
        const attributeCount = flat[index++];
        for (let attribute = 0; attribute < attributeCount; attribute++) {
            element.setAttribute(resolveToken(flat[index++], dictionary.attributes, 'attribute'), flat[index++]);
        }
        frame.parent.append(element);

        const childCount = flat[index++];
        if (childCount > 0) {
            const childParent = tag === 'template' && element.content ? element.content : element;
            frames.push({
                parent: childParent,
                remaining: childCount,
                namespace: tag === 'foreignObject' ? null : namespace,
            });
        }
    }

    return { fragment, pointers };
}

export function buildDictionaryFragment(payload, document) {
    if (!payload || payload.version !== dictionary.version || payload.dictionary !== dictionary.fingerprint) {
        throw new TypeError('DOM dictionary mismatch.');
    }

    return buildFlatFragment(payload.flat, document).fragment;
}

export function buildChunkedFragment(payload, document) {
    const session = createChunkSession(payload, document);

    while (session.hydrateNext()) {}

    return session.fragment;
}

export async function buildChunkedFragmentAsync(
    payload,
    document,
    { yieldEvery = 4, yieldControl = defaultYield } = {},
) {
    if (!Number.isInteger(yieldEvery) || yieldEvery < 1) {
        throw new TypeError('yieldEvery must be a positive integer.');
    }

    const session = createChunkSession(payload, document);
    let hydrated = 0;

    while (session.hydrateNext()) {
        hydrated++;
        if (session.remainingChunks > 0 && hydrated % yieldEvery === 0) await yieldControl();
    }

    return session.fragment;
}

export function createChunkSession(payload, document) {
    const entry = initializeChunks(payload, document);

    return {
        fragment: entry.fragment,
        get remainingChunks() {
            return entry.pointers.size;
        },
        hydrateNext() {
            if (entry.pointers.size === 0) return false;

            hydrateNextChunk(payload, document, entry.pointers);

            return true;
        },
    };
}

function initializeChunks(payload, document) {
    if (!payload || payload.version !== dictionary.version || payload.dictionary !== dictionary.fingerprint) {
        throw new TypeError('Invalid chunked DOM envelope.');
    }

    return buildFlatFragment(payload.entry, document, { allowPointers: true });
}

function hydrateNextChunk(payload, document, pointers) {
    const [chunkId, placeholder] = pointers.entries().next().value;
    pointers.delete(chunkId);
    const chunk = payload.chunks?.[chunkId];

    if (!chunk) throw new TypeError(`Missing DOM chunk: ${chunkId}`);
    const decoded = buildFlatFragment(chunk, document, { allowPointers: true });
    for (const [nestedId, nestedPlaceholder] of decoded.pointers) pointers.set(nestedId, nestedPlaceholder);
    placeholder.replaceWith(decoded.fragment);
}

function defaultYield() {
    if (globalThis.scheduler?.yield) return globalThis.scheduler.yield();

    return new Promise(resolve => requestAnimationFrame(resolve));
}

function resolveToken(token, values, kind) {
    if (typeof token === 'string') return token;
    if (!Number.isInteger(token) || typeof values[token] !== 'string') {
        throw new TypeError(`Unknown DOM ${kind} token: ${token}`);
    }
    return values[token];
}

function isToken(value) {
    return typeof value === 'string' || Number.isInteger(value);
}
