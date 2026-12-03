import { Decoder } from '@msgpack/msgpack';
import {
    buildChunkedFragment,
    buildDictionaryFragment,
    buildFlatFragment,
    createChunkSession,
} from './codec.js';

const payloads = JSON.parse(document.querySelector('#dom-benchmark-payloads').textContent);
const sandbox = document.querySelector('[data-benchmark-sandbox]');
const resultsBody = document.querySelector('[data-benchmark-results]');
const status = document.querySelector('[data-benchmark-status]');
const progress = document.querySelector('[data-benchmark-progress]');
const progressText = document.querySelector('[data-benchmark-progress-text]');
const errorBox = document.querySelector('[data-benchmark-error]');
const iterationSelect = document.querySelector('[data-benchmark-iterations]');
const runAllButton = document.querySelector('[data-benchmark-run-all]');
const clearButton = document.querySelector('[data-benchmark-clear]');
const formatButtons = [...document.querySelectorAll('[data-benchmark-format]')];
const nodeCount = document.querySelector('[data-benchmark-node-count]');
const decoder = new Decoder();
const binaryPayloads = new Map();
const formatNames = new Map(formatButtons.map(button => [button.dataset.benchmarkFormat, button.textContent.trim()]));
const formatOrder = [...formatNames.keys()];
let baselineDigest;
let running = false;

iterationSelect.value = payloads.sourceBytes >= 5_000_000 ? '1' : payloads.sourceBytes >= 1_000_000 ? '3' : '10';

for (const button of formatButtons) {
    button.addEventListener('click', () => runFormats([button.dataset.benchmarkFormat]));
}

runAllButton.addEventListener('click', () => runFormats(formatOrder));
clearButton.addEventListener('click', () => {
    sandbox.replaceChildren();
    nodeCount.textContent = '0 elements';
});

async function runFormats(formats) {
    if (running) return;

    running = true;
    setControlsDisabled(true);
    showError('');

    try {
        baselineDigest ??= semanticDigest(htmlFragment(payloads.rawHtml));
        const iterations = Number(iterationSelect.value);

        for (let index = 0; index < formats.length; index++) {
            const format = formats[index];
            setStatus(`Running ${formatNames.get(format)}…`, index / formats.length * 100);
            const result = format === 'chunk-progressive'
                ? await measureProgressive(format, iterations, index, formats.length)
                : await measureStandard(format, iterations, index, formats.length);
            renderResult(result);
            await nextPaint();
        }

        setStatus(`Completed ${formats.length} format(s).`, 100);
    } catch (error) {
        showError(`Benchmark failed: ${error instanceof Error ? error.message : String(error)}`);
        setStatus('Failed.', 0);
    } finally {
        running = false;
        setControlsDisabled(false);
    }
}

async function measureStandard(format, iterations, formatIndex, formatCount) {
    prepareBinaryPayload(format);
    const observer = observeLongTasks();
    const samples = createSamples();
    const heapBefore = currentHeap();

    for (let iteration = 0; iteration < iterations; iteration++) {
        const totalStart = performance.now();
        const decodeStart = performance.now();
        const decoded = decodeFormat(format);
        const decodeMs = performance.now() - decodeStart;

        const buildStart = performance.now();
        const fragment = buildFormat(format, decoded);
        const buildMs = performance.now() - buildStart;

        const layoutStart = performance.now();
        sandbox.replaceChildren(fragment);
        forceLayout();
        const mountLayoutMs = performance.now() - layoutStart;
        const syncBlockMs = performance.now() - totalStart;

        await nextPaint();
        const firstPaintMs = performance.now() - totalStart;
        const completeMs = performance.now() - totalStart;

        pushSample(samples, { decodeMs, buildMs, mountLayoutMs, firstPaintMs, completeMs, syncBlockMs });
        updateIterationProgress(format, iteration + 1, iterations, formatIndex, formatCount);
    }

    const longTasks = await observer.stop();

    return finishResult(format, samples, longTasks, heapBefore);
}

async function measureProgressive(format, iterations, formatIndex, formatCount) {
    const bytes = prepareBinaryPayload(format);
    const observer = observeLongTasks();
    const samples = createSamples();
    const heapBefore = currentHeap();

    for (let iteration = 0; iteration < iterations; iteration++) {
        const totalStart = performance.now();
        const decodeStart = performance.now();
        const payload = decoder.decode(bytes);
        const decodeMs = performance.now() - decodeStart;

        const buildStart = performance.now();
        const session = createChunkSession(payload, document);
        const buildMs = performance.now() - buildStart;
        const totalChunks = session.remainingChunks;

        const layoutStart = performance.now();
        sandbox.replaceChildren(session.fragment);
        forceLayout();
        let mountLayoutMs = performance.now() - layoutStart;
        let syncBlockMs = performance.now() - totalStart;
        await nextPaint();
        const firstPaintMs = performance.now() - totalStart;

        let hydratedChunks = 0;
        while (session.remainingChunks > 0) {
            const batchStart = performance.now();
            do {
                if (!session.hydrateNext()) break;
                hydratedChunks++;
            } while (performance.now() - batchStart < 8);
            forceLayout();
            const batchMs = performance.now() - batchStart;
            mountLayoutMs += batchMs;
            syncBlockMs = Math.max(syncBlockMs, batchMs);
            updateChunkProgress(format, iteration, iterations, hydratedChunks, totalChunks, formatIndex, formatCount);
            if (session.remainingChunks > 0) await nextFrame();
        }

        await nextPaint();
        const completeMs = performance.now() - totalStart;
        pushSample(samples, {
            decodeMs,
            buildMs,
            mountLayoutMs,
            firstPaintMs,
            completeMs,
            syncBlockMs,
        });
    }

    const longTasks = await observer.stop();

    return finishResult(format, samples, longTasks, heapBefore);
}

function decodeFormat(format) {
    switch (format) {
        case 'raw-html': return payloads.rawHtml;
        case 'minified-html': return payloads.minifiedHtml;
        case 'flat-json': return JSON.parse(payloads.flatJson);
        case 'flat-msgpack': return decoder.decode(prepareBinaryPayload(format));
        case 'dict-msgpack': return decoder.decode(prepareBinaryPayload(format));
        case 'chunk-msgpack': return decoder.decode(prepareBinaryPayload(format));
        default: throw new TypeError(`Unknown benchmark format: ${format}`);
    }
}

function buildFormat(format, decoded) {
    switch (format) {
        case 'raw-html':
        case 'minified-html':
            return htmlFragment(decoded);
        case 'flat-json':
        case 'flat-msgpack':
            return buildFlatFragment(decoded, document).fragment;
        case 'dict-msgpack':
            return buildDictionaryFragment(decoded, document);
        case 'chunk-msgpack':
            return buildChunkedFragment(decoded, document);
        default:
            throw new TypeError(`Unknown benchmark format: ${format}`);
    }
}

function prepareBinaryPayload(format) {
    const field = {
        'flat-msgpack': 'flatMessagePack',
        'dict-msgpack': 'dictionaryMessagePack',
        'chunk-msgpack': 'chunkMessagePack',
        'chunk-progressive': 'chunkMessagePack',
    }[format];

    if (!field) return null;
    if (!binaryPayloads.has(field)) binaryPayloads.set(field, fromBase64(payloads[field]));

    return binaryPayloads.get(field);
}

function finishResult(format, samples, longTasks, heapBefore) {
    const digest = semanticDigest(sandbox);
    nodeCount.textContent = `${digest.elements.toLocaleString()} elements`;

    return {
        format,
        decodeP50: percentile(samples.decode, 0.50),
        decodeP95: percentile(samples.decode, 0.95),
        buildP50: percentile(samples.build, 0.50),
        buildP95: percentile(samples.build, 0.95),
        mountLayoutP50: percentile(samples.mountLayout, 0.50),
        firstPaintP50: percentile(samples.firstPaint, 0.50),
        completeP50: percentile(samples.complete, 0.50),
        completeP95: percentile(samples.complete, 0.95),
        maxSyncBlock: Math.max(...samples.syncBlock),
        longTaskCount: longTasks === null ? null : longTasks.length,
        longestTask: longTasks === null || longTasks.length === 0 ? 0 : Math.max(...longTasks.map(entry => entry.duration)),
        heapDelta: heapBefore === null ? null : currentHeap() - heapBefore,
        semanticMatch: digest.value === baselineDigest.value,
    };
}

function renderResult(result) {
    resultsBody.querySelector('[data-empty-result]')?.remove();
    resultsBody.querySelector(`[data-result-format="${result.format}"]`)?.remove();

    const row = document.createElement('tr');
    row.dataset.resultFormat = result.format;
    const values = [
        formatNames.get(result.format),
        payloads.payloadBytes[result.format].toLocaleString(),
        `${ms(result.decodeP50)} / ${ms(result.decodeP95)}`,
        `${ms(result.buildP50)} / ${ms(result.buildP95)}`,
        ms(result.mountLayoutP50),
        ms(result.firstPaintP50),
        `${ms(result.completeP50)} / ${ms(result.completeP95)}`,
        ms(result.maxSyncBlock),
        result.longTaskCount === null ? 'unsupported' : `${result.longTaskCount} / ${ms(result.longestTask)}`,
        result.heapDelta === null ? 'unsupported' : bytes(result.heapDelta),
        result.semanticMatch ? 'pass' : 'FAIL',
    ];

    for (const value of values) {
        const cell = document.createElement('td');
        cell.className = 'whitespace-nowrap px-3 py-2';
        cell.textContent = value;
        row.append(cell);
    }
    row.lastElementChild.className += result.semanticMatch ? ' text-emerald-400' : ' text-red-400';
    resultsBody.append(row);
}

function semanticDigest(root) {
    const protectedTags = new Set(['PRE', 'TEXTAREA', 'SCRIPT', 'STYLE', 'TEMPLATE']);
    const booleanAttributes = new Set([
        'allowfullscreen', 'async', 'autofocus', 'autoplay', 'checked', 'controls', 'default',
        'defer', 'disabled', 'formnovalidate', 'hidden', 'inert', 'ismap', 'itemscope', 'loop',
        'multiple', 'muted', 'nomodule', 'novalidate', 'open', 'playsinline', 'readonly',
        'required', 'reversed', 'selected',
    ]);
    const stack = [...root.childNodes].reverse().map(node => ({ node, preserveWhitespace: false, rootLevel: true }));
    let hash = 2166136261;
    let elements = 0;

    while (stack.length > 0) {
        const item = stack.pop();
        if (item.close) {
            hash = hashText(hash, ')');
            continue;
        }
        const node = item.node;

        if (node.nodeType === Node.TEXT_NODE) {
            if (item.rootLevel && !item.preserveWhitespace && /^\s*$/.test(node.data)) continue;
            hash = hashText(hash, `t:${item.preserveWhitespace ? node.data : node.data.replace(/\s+/g, ' ')}`);
            continue;
        }
        if (node.nodeType === Node.COMMENT_NODE) {
            hash = hashText(hash, `c:${node.data}`);
            continue;
        }
        if (node.nodeType !== Node.ELEMENT_NODE) continue;

        elements++;
        const attributes = [...node.attributes]
            .map(attribute => booleanAttributes.has(attribute.name.toLowerCase())
                ? attribute.name.toLowerCase()
                : `${attribute.name}=${attribute.value}`)
            .sort()
            .join('|');
        hash = hashText(hash, `e:${node.namespaceURI}:${node.tagName}[${attributes}]`);
        const children = node.tagName === 'TEMPLATE' ? node.content.childNodes : node.childNodes;
        const preserveWhitespace = item.preserveWhitespace || protectedTags.has(node.tagName);
        stack.push({ close: true });
        for (let index = children.length - 1; index >= 0; index--) {
            stack.push({ node: children[index], preserveWhitespace, rootLevel: false });
        }
    }

    return { value: `${hash >>> 0}:${elements}`, elements };
}

function hashText(hash, value) {
    for (let index = 0; index < value.length; index++) {
        hash ^= value.charCodeAt(index);
        hash = Math.imul(hash, 16777619);
    }

    return hash;
}

function createSamples() {
    return { decode: [], build: [], mountLayout: [], firstPaint: [], complete: [], syncBlock: [] };
}

function pushSample(samples, sample) {
    samples.decode.push(sample.decodeMs);
    samples.build.push(sample.buildMs);
    samples.mountLayout.push(sample.mountLayoutMs);
    samples.firstPaint.push(sample.firstPaintMs);
    samples.complete.push(sample.completeMs);
    samples.syncBlock.push(sample.syncBlockMs);
}

function observeLongTasks() {
    const entries = [];
    if (!globalThis.PerformanceObserver?.supportedEntryTypes?.includes('longtask')) {
        return { stop: async () => null };
    }

    const observer = new PerformanceObserver(list => entries.push(...list.getEntries()));
    observer.observe({ type: 'longtask', buffered: false });

    return {
        async stop() {
            await nextFrame();
            entries.push(...observer.takeRecords());
            observer.disconnect();
            return entries;
        },
    };
}

function forceLayout() {
    sandbox.getBoundingClientRect();
    sandbox.lastElementChild?.getBoundingClientRect();
}

function updateIterationProgress(format, completed, iterations, formatIndex, formatCount) {
    const withinFormat = completed / iterations;
    const overall = (formatIndex + withinFormat) / formatCount * 100;
    setStatus(`${formatNames.get(format)} iteration ${completed}/${iterations}`, overall);
}

function updateChunkProgress(format, iteration, iterations, hydrated, total, formatIndex, formatCount) {
    const chunkProgress = total === 0 ? 1 : hydrated / total;
    const withinFormat = (iteration + chunkProgress) / iterations;
    const overall = (formatIndex + withinFormat) / formatCount * 100;
    setStatus(`${formatNames.get(format)} chunks ${hydrated}/${total}`, overall);
}

function setStatus(message, value) {
    const percentage = Math.max(0, Math.min(100, value));
    status.textContent = message;
    progress.value = percentage;
    progressText.textContent = `${percentage.toFixed(0)}%`;
}

function setControlsDisabled(disabled) {
    runAllButton.disabled = disabled;
    clearButton.disabled = disabled;
    iterationSelect.disabled = disabled;
    for (const button of formatButtons) button.disabled = disabled;
}

function showError(message) {
    errorBox.textContent = message;
    errorBox.classList.toggle('hidden', message === '');
}

function htmlFragment(html) {
    const template = document.createElement('template');
    template.innerHTML = html;
    return template.content;
}

function percentile(values, fraction) {
    const sorted = [...values].sort((left, right) => left - right);
    return sorted[Math.max(0, Math.ceil(sorted.length * fraction) - 1)];
}

function nextFrame() {
    return new Promise(resolve => requestAnimationFrame(resolve));
}

async function nextPaint() {
    await nextFrame();
    await nextFrame();
}

function currentHeap() {
    return performance.memory?.usedJSHeapSize ?? null;
}

function ms(value) {
    return `${value.toFixed(2)} ms`;
}

function bytes(value) {
    const sign = value < 0 ? '-' : '';
    return `${sign}${(Math.abs(value) / 1_048_576).toFixed(2)} MB`;
}

function fromBase64(value) {
    return Uint8Array.from(atob(value), character => character.charCodeAt(0));
}
