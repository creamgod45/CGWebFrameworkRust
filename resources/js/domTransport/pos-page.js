import { DomFrameParser, DomStreamSession, decodePacketHtml } from './stream.js';
import { computeVirtualWindow } from './virtual-list.js';

const app = document.querySelector('[data-pos-app]');
if (app) boot(app);

function boot(root) {
    const elements = {
        warehouse: root.querySelector('[data-pos-warehouse]'),
        search: root.querySelector('[data-pos-search]'),
        viewport: root.querySelector('[data-pos-viewport]'),
        items: root.querySelector('[data-pos-items]'),
        topSpacer: root.querySelector('[data-pos-top-spacer]'),
        bottomSpacer: root.querySelector('[data-pos-bottom-spacer]'),
        empty: root.querySelector('[data-pos-empty]'),
        status: root.querySelector('[data-pos-status]'),
        packetCount: root.querySelector('[data-pos-packets]'),
        wire: root.querySelector('[data-pos-wire]'),
        nodeCount: root.querySelector('[data-pos-nodes]'),
        loaded: root.querySelector('[data-pos-loaded]'),
        time: root.querySelector('[data-pos-time]'),
        cartItems: root.querySelector('[data-pos-cart-items]'),
        subtotal: root.querySelector('[data-pos-subtotal]'),
        tax: root.querySelector('[data-pos-tax]'),
        total: root.querySelector('[data-pos-total]'),
        checkout: root.querySelector('[data-pos-checkout]'),
        receiptStatus: root.querySelector('[data-pos-receipt-status]'),
    };
    const state = {
        products: [],
        selectedIndex: 0,
        cart: new Map(),
        controller: null,
        loadId: 0,
        renderFrame: null,
        wireBytes: 0,
        receivedPackets: 0,
        totalPackets: 0,
        startedAt: 0,
    };
    const rowHeight = 104;
    const maxLiveItems = positiveInteger(root.dataset.maxLiveItems, 100);
    const overscanViewports = positiveInteger(root.dataset.overscanViewports, 2);
    const maxFrameBytes = positiveInteger(root.dataset.maxFrameBytes, 73_728);
    const maxDecodedBytes = positiveInteger(root.dataset.maxDecodedBytes, 65_536);
    const maxPackets = positiveInteger(root.dataset.maxPackets, 100);
    const mainThreadBudget = positiveInteger(root.dataset.mainThreadBudgetMs, 8);

    const scheduleRender = () => {
        if (state.renderFrame !== null) return;
        state.renderFrame = requestAnimationFrame(() => {
            state.renderFrame = null;
            renderProducts();
        });
    };

    const renderProducts = () => {
        const window = computeVirtualWindow({
            totalItems: state.products.length,
            scrollTop: elements.viewport.scrollTop,
            viewportHeight: elements.viewport.clientHeight,
            rowHeight,
            maxLiveItems,
            overscanViewports,
        });
        elements.topSpacer.style.height = `${window.topSpacer}px`;
        elements.bottomSpacer.style.height = `${window.bottomSpacer}px`;

        const template = document.createElement('template');
        template.innerHTML = state.products.slice(window.start, window.end).join('');
        [...template.content.children].forEach((product, offset) => {
            const index = window.start + offset;
            product.dataset.posIndex = String(index);
            product.setAttribute('role', 'option');
            product.setAttribute('aria-selected', index === state.selectedIndex ? 'true' : 'false');
            if (index === state.selectedIndex) product.classList.add('outline', 'outline-1', 'outline-[#d7ff3f]');
        });
        elements.items.replaceChildren(template.content);
        elements.nodeCount.textContent = String(elements.items.querySelectorAll('*').length);
    };

    const resetCatalog = () => {
        state.products = [];
        state.selectedIndex = 0;
        state.wireBytes = 0;
        state.receivedPackets = 0;
        state.totalPackets = 0;
        elements.viewport.scrollTop = 0;
        elements.items.replaceChildren();
        elements.topSpacer.style.height = '0px';
        elements.bottomSpacer.style.height = '0px';
        elements.empty.classList.remove('hidden');
        elements.empty.innerHTML = '<div class="text-center"><span class="mx-auto mb-3 block size-8 animate-pulse border-2 border-[#d7ff3f] border-t-transparent"></span><p class="font-mono text-xs uppercase tracking-[0.2em] text-stone-500">Opening binary stream</p></div>';
        updateMetrics();
    };

    const loadCatalog = async () => {
        state.controller?.abort();
        state.controller = new AbortController();
        const loadId = ++state.loadId;
        state.startedAt = performance.now();
        resetCatalog();
        elements.status.textContent = 'Connecting…';

        const url = new URL(root.dataset.streamUrl, window.location.origin);
        url.searchParams.set('warehouse', elements.warehouse.value);
        const query = elements.search.value.trim();
        if (query !== '') url.searchParams.set('q', query);

        try {
            const response = await fetch(url, {
                headers: { Accept: 'application/vnd.cg-dom-stream, application/json' },
                signal: state.controller.signal,
                credentials: 'same-origin',
            });
            if (!response.ok || !response.body) throw new Error(await responseMessage(response));

            const parser = new DomFrameParser({ maxFrameBytes });
            const session = new DomStreamSession({ maxPackets, maxDecodedBytes });
            const reader = response.body.getReader();
            let sliceStartedAt = performance.now();

            while (true) {
                const { value, done } = await reader.read();
                if (done) break;
                if (loadId !== state.loadId) return;
                state.wireBytes += value.byteLength;

                for (const frame of parser.push(value)) {
                    const event = session.accept(frame);
                    if (event.type === 'meta') {
                        state.totalPackets = event.packetCount;
                        elements.status.textContent = `Streaming ${event.totalItems} products · ${event.algorithm}`;
                    } else if (event.type === 'packet') {
                        const html = await decodePacketHtml(event);
                        if (loadId !== state.loadId) return;
                        state.products.push(...extractProducts(html, event.itemCount));
                        state.receivedPackets++;
                        elements.empty.classList.add('hidden');
                        scheduleRender();
                        if (performance.now() - sliceStartedAt >= mainThreadBudget) {
                            await yieldMainThread();
                            sliceStartedAt = performance.now();
                        }
                    } else if (event.type === 'end') {
                        elements.status.textContent = state.products.length === 0 ? 'No matching products' : `Ready · CRC ${event.checksum}`;
                    }
                    updateMetrics();
                }
            }

            parser.finish();
            session.finish();
            if (state.products.length === 0) showEmpty('找不到商品', '換個關鍵字，或切回全部商品。');
        } catch (error) {
            if (loadId !== state.loadId || error.name === 'AbortError') return;
            showEmpty('串流停止', error instanceof Error ? error.message : 'Unknown stream failure.');
            elements.status.textContent = 'Failed safely';
        } finally {
            if (loadId === state.loadId) updateMetrics();
        }
    };

    const updateMetrics = () => {
        elements.packetCount.textContent = `${state.receivedPackets}/${state.totalPackets}`;
        elements.wire.textContent = formatBytes(state.wireBytes);
        elements.loaded.textContent = String(state.products.length);
        elements.time.textContent = String(Math.round(Math.max(0, performance.now() - state.startedAt)));
    };

    const showEmpty = (title, message) => {
        elements.empty.classList.remove('hidden');
        elements.empty.innerHTML = '';
        const box = document.createElement('div');
        box.className = 'max-w-sm px-6 text-center';
        box.append(
            textNode('p', title, 'font-black text-stone-200'),
            textNode('p', message, 'mt-2 text-xs leading-5 text-stone-500'),
        );
        elements.empty.append(box);
    };

    const addProduct = productElement => {
        const sku = productElement.dataset.sku;
        const existing = state.cart.get(sku);
        const available = Number(productElement.dataset.available);
        const quantity = Math.min(available, (existing?.quantity ?? 0) + 1);
        state.cart.set(sku, {
            sku,
            name: productElement.dataset.name,
            unit: productElement.dataset.unit,
            priceCents: Number(productElement.dataset.priceCents),
            available,
            quantity,
        });
        renderCart();
    };

    const renderCart = () => {
        elements.cartItems.replaceChildren();
        let subtotal = 0;

        for (const product of state.cart.values()) {
            subtotal += product.priceCents * product.quantity;
            const row = document.createElement('div');
            row.className = 'grid grid-cols-[minmax(0,1fr)_auto] gap-3 py-3';
            const description = document.createElement('div');
            description.append(
                textNode('p', product.name, 'truncate text-xs font-bold'),
                textNode('p', product.sku, 'mt-1 font-mono text-[9px] text-stone-500'),
            );
            const controls = document.createElement('div');
            controls.className = 'flex items-center gap-2 font-mono text-xs';
            controls.append(
                cartButton('−', product.sku, 'decrease'),
                textNode('span', String(product.quantity), 'w-5 text-center font-bold tabular-nums'),
                cartButton('+', product.sku, 'increase'),
                textNode('span', formatCurrency(product.priceCents * product.quantity), 'ml-2 w-20 text-right font-bold tabular-nums'),
            );
            row.append(description, controls);
            elements.cartItems.append(row);
        }

        if (state.cart.size === 0) {
            elements.cartItems.append(textNode('p', '掃描商品開始結帳', 'py-10 text-center font-mono text-xs text-stone-400'));
        }

        const tax = Math.round(subtotal * 0.05);
        elements.subtotal.textContent = formatCurrency(subtotal);
        elements.tax.textContent = formatCurrency(tax);
        elements.total.textContent = formatCurrency(subtotal + tax);
        elements.checkout.disabled = state.cart.size === 0;
    };

    const moveSelection = direction => {
        if (state.products.length === 0) return;
        state.selectedIndex = Math.max(0, Math.min(state.products.length - 1, state.selectedIndex + direction));
        elements.viewport.scrollTop = state.selectedIndex * rowHeight;
        scheduleRender();
    };

    elements.viewport.addEventListener('scroll', scheduleRender, { passive: true });
    elements.viewport.addEventListener('click', event => {
        const product = event.target.closest('[data-pos-product]');
        if (!product) return;
        state.selectedIndex = Number(product.dataset.posIndex);
        if (event.target.closest('[data-pos-add]')) addProduct(product);
        scheduleRender();
    });
    elements.cartItems.addEventListener('click', event => {
        const button = event.target.closest('[data-cart-action]');
        if (!button) return;
        const product = state.cart.get(button.dataset.cartSku);
        if (!product) return;
        product.quantity += button.dataset.cartAction === 'increase' ? 1 : -1;
        product.quantity = Math.min(product.available, product.quantity);
        if (product.quantity < 1) state.cart.delete(product.sku);
        renderCart();
    });
    elements.checkout.addEventListener('click', () => {
        elements.receiptStatus.textContent = `DEMO SALE ${new Date().toLocaleTimeString('zh-TW')} · NO DATABASE WRITE`;
        state.cart.clear();
        renderCart();
    });
    elements.warehouse.addEventListener('change', loadCatalog);
    elements.search.addEventListener('input', debounce(loadCatalog, 260));
    root.querySelectorAll('[data-pos-query]').forEach(button => button.addEventListener('click', () => {
        elements.search.value = button.dataset.posQuery;
        loadCatalog();
    }));
    document.addEventListener('keydown', event => {
        if (event.key === '/' && !isTyping(event.target)) {
            event.preventDefault();
            elements.search.focus();
        } else if (!isTyping(event.target) && event.key === 'ArrowDown') {
            event.preventDefault();
            moveSelection(1);
        } else if (!isTyping(event.target) && event.key === 'ArrowUp') {
            event.preventDefault();
            moveSelection(-1);
        } else if (!isTyping(event.target) && event.key === 'Enter') {
            const selected = elements.items.querySelector(`[data-pos-index="${state.selectedIndex}"]`);
            if (selected) addProduct(selected);
        }
    });

    renderCart();
    loadCatalog();
}

function extractProducts(html, expectedCount) {
    const template = document.createElement('template');
    template.innerHTML = html;
    const products = [...template.content.children];

    if (products.length !== expectedCount || products.some(product => !product.matches('[data-dom-chunk-item][data-pos-product]'))) {
        throw new TypeError('DOM packet does not contain expected product items.');
    }

    return products.map(product => product.outerHTML);
}

function cartButton(label, sku, action) {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'grid size-6 place-items-center border border-stone-400 font-bold hover:bg-stone-900 hover:text-white';
    button.textContent = label;
    button.dataset.cartSku = sku;
    button.dataset.cartAction = action;

    return button;
}

function textNode(tag, text, className) {
    const node = document.createElement(tag);
    node.className = className;
    node.textContent = text;

    return node;
}

function formatCurrency(cents) {
    return new Intl.NumberFormat('zh-TW', { style: 'currency', currency: 'TWD', maximumFractionDigits: 0 }).format(cents / 100);
}

function formatBytes(bytes) {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1_048_576) return `${(bytes / 1024).toFixed(1)} KiB`;

    return `${(bytes / 1_048_576).toFixed(2)} MiB`;
}

function positiveInteger(value, fallback) {
    const parsed = Number.parseInt(value, 10);

    return Number.isInteger(parsed) && parsed > 0 ? parsed : fallback;
}

function isTyping(target) {
    return target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement;
}

function debounce(callback, milliseconds) {
    let timeout;

    return (...arguments_) => {
        clearTimeout(timeout);
        timeout = setTimeout(() => callback(...arguments_), milliseconds);
    };
}

async function responseMessage(response) {
    try {
        const payload = await response.json();

        return payload.message ?? Object.values(payload.errors ?? {}).flat()[0] ?? `HTTP ${response.status}`;
    } catch {
        return `HTTP ${response.status}`;
    }
}

function yieldMainThread() {
    if (globalThis.scheduler?.yield) return globalThis.scheduler.yield();

    return new Promise(resolve => requestAnimationFrame(resolve));
}
