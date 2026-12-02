const MAX_PIPELINE = 20;
const busyHosts = new WeakMap();
const busyElements = new WeakMap();

function failure(kind, message, extra = {}) {
    return {
        ok: false,
        data: {},
        pipeline: [],
        kind,
        message,
        errors: {},
        ...extra,
    };
}

/**
 * 送不到伺服器（或閘道說伺服器不在）的失敗。
 *
 * 跟 fatal 分開，因為兩者對使用者的意義不同：fatal 是程式壞了、要記錄；
 * network 是使用者那一端的狀態，不是 bug，不送進錯誤回報。
 *
 *   reason: 'offline'      fetch 本身失敗（斷網、DNS、連線被拒）—— 會亮全站離線提示
 *   reason: 'unavailable'  有回應但是 502/503/504 且不是 linker 的 JSON —— 網路通，伺服器不在
 *
 * 訊息是**固定文字**，由 linker.js 從語系檔取，不帶任何伺服器內容。
 * 這裡的 message 只是語系檔漏載時的退路。
 *
 * **不自動重送。** 斷線時請求可能已經到了伺服器、只是回應斷在半路 ——
 * 重送寫入會變成兩筆；也不為了重送去換 CSRF token 或簽章網址。
 */
const NETWORK_MESSAGES = {
    offline: '網路連線失敗，這次操作可能沒有完成。恢復連線後請再試一次。',
    unavailable: '伺服器暫時無法回應，請稍後再試。',
};

function networkFailure(reason, extra = {}) {
    return failure('network', NETWORK_MESSAGES[reason], { reason, ...extra });
}

/** fetch 只有在「根本沒拿到回應」時才 reject，規格上是 TypeError；中途取消是 AbortError */
export function isNetworkError(error) {
    return error instanceof TypeError || error?.name === 'AbortError';
}

function isLinkerPayload(payload) {
    return payload !== null
        && typeof payload === 'object'
        && typeof payload.ok === 'boolean';
}

export function buildLinkerRequest(host, method, args, { endpoint, csrfToken }) {
    const stateless = host.dataset.linkerMode === 'stateless';
    const url = stateless ? host.dataset.linkerUrl : endpoint;

    if (typeof url !== 'string' || url.trim() === '') {
        throw new Error('Missing Linker endpoint.');
    }

    const body = stateless
        ? { method, args }
        : {
            component: host.dataset.linker,
            instance: host.dataset.linkerInstance,
            rev: Number(host.dataset.linkerRev || 0),
            method,
            args,
        };

    return {
        url,
        options: {
            method: 'POST',
            credentials: 'same-origin',
            headers: {
                'Content-Type': 'application/json',
                'X-CSRF-TOKEN': csrfToken,
                'X-Requested-With': 'XMLHttpRequest',
                Accept: 'application/json',
            },
            body: JSON.stringify(body),
        },
    };
}

export async function normalizeLinkerResponse(response) {
    let payload = null;

    try {
        payload = await response.json();
    } catch {
        payload = null;
    }

    const result = classifyLinkerResponse(response, payload);

    // 失敗回應也可能帶著失敗前的 dump（例外前呼叫過 dump()），不要丟掉
    if (payload && typeof payload === 'object' && payload.debug && result !== payload) {
        result.debug = payload.debug;
    }

    return result;
}

function classifyLinkerResponse(response, payload) {
    if (response.status === 419) {
        return failure('expired', '頁面驗證已過期，請重新整理後再試。');
    }

    if (response.status === 429) {
        return failure('service', payload?.message || '操作過於頻繁，請稍後再試。');
    }

    // 閘道錯誤又不是 linker 的 JSON：php-fpm 掛了、維護模式、部署中 —— 不是程式錯誤
    if ([502, 503, 504].includes(response.status) && !isLinkerPayload(payload)) {
        return networkFailure('unavailable', { status: response.status });
    }

    if (response.status >= 500) {
        return failure('fatal', payload?.message || ('HTTP ' + response.status), {
            server: payload,
        });
    }

    if (response.status === 401 || response.status === 403) {
        return failure('policy', payload?.message || '沒有權限執行此操作。');
    }

    if (isLinkerPayload(payload)) {
        return payload;
    }

    return failure('fatal', response.ok ? 'Linker 回應不是有效 JSON。' : ('HTTP ' + response.status));
}

export async function requestLinker(host, method, args, {
    endpoint,
    csrfToken,
    fetchImpl = globalThis.fetch,
    reportError = () => {},
}) {
    let request;
    let response;

    try {
        request = buildLinkerRequest(host, method, args, { endpoint, csrfToken });
        response = await fetchImpl(request.url, request.options);
    } catch (error) {
        // 已經組好請求、是 fetch 自己失敗 → 連線問題，不是 bug，不回報。
        // 組請求就失敗（缺端點）或 fetch 丟了別種錯 → 照舊當 fatal
        if (request && isNetworkError(error)) {
            return networkFailure('offline');
        }

        return reportTransportFailure(request, reportError);
    }

    try {
        return await normalizeLinkerResponse(response);
    } catch {
        return reportTransportFailure(request, reportError);
    }
}

function reportTransportFailure(request, reportError) {
    const requestUrl = String(request?.url || '');
    const safeError = new Error('Linker 網路請求失敗。');

    safeError.name = 'LinkerTransportError';

    reportError(safeError, {
        request: {
            method: request?.options?.method || 'POST',
            url: requestUrl.split('?')[0],
        },
    });

    return failure('fatal', safeError.message, { reported: true });
}

export function applyTransportCursor(host, payload) {
    if (host.dataset.linkerMode === 'stateless') {
        if (typeof payload.url === 'string' && payload.url !== '') {
            host.dataset.linkerUrl = payload.url;
        }

        return;
    }

    if (typeof payload.rev === 'number') {
        host.dataset.linkerRev = String(payload.rev);
    }
}

export function createHostQueue(reportError = () => {}) {
    const queues = new WeakMap();

    return function enqueue(host, task) {
        const previous = queues.get(host) || Promise.resolve();
        const next = previous.then(task);
        const guarded = next.catch(() => {
            const safeError = new Error('Linker 呼叫失敗。');

            safeError.name = 'LinkerQueueError';
            reportError(safeError, {
                host: {
                    alias: host.dataset.linker || '',
                    mode: host.dataset.linkerMode || 'stateful',
                },
            });

            return failure('fatal', safeError.message);
        });

        queues.set(host, guarded);

        const release = () => {
            if (queues.get(host) === guarded) {
                queues.delete(host);
            }
        };

        guarded.then(release, release);

        return guarded;
    };
}

export async function withBusy(host, element, action) {
    let hostState = busyHosts.get(host);

    if (!hostState) {
        const hadBusy = host.hasAttribute('aria-busy');
        hostState = {
            count: 0,
            hadBusy,
            busyValue: hadBusy ? host.getAttribute('aria-busy') : null,
        };
        busyHosts.set(host, hostState);
    }

    hostState.count++;

    const canDisable = element !== null && element !== undefined && 'disabled' in element;
    let elementState = canDisable ? busyElements.get(element) : null;

    if (canDisable && !elementState) {
        elementState = { count: 0, wasDisabled: element.disabled };
        busyElements.set(element, elementState);
    }

    host.setAttribute('aria-busy', 'true');

    if (canDisable) {
        elementState.count++;
        element.disabled = true;
    }

    try {
        return await action();
    } finally {
        hostState.count--;

        if (hostState.count === 0) {
            busyHosts.delete(host);

            if (hostState.hadBusy) {
                host.setAttribute('aria-busy', hostState.busyValue ?? '');
            } else {
                host.removeAttribute('aria-busy');
            }
        }

        if (canDisable) {
            elementState.count--;

            if (elementState.count === 0) {
                busyElements.delete(element);
                element.disabled = elementState.wasDisabled;
            }
        }
    }
}

export async function runPipeline(pipeline, context, failed = false, {
    hasAction,
    runAction,
    reportError,
    warn = () => {},
}) {
    if (!Array.isArray(pipeline) || pipeline.length === 0) {
        return;
    }

    if (pipeline.length > MAX_PIPELINE) {
        warn('linker：pipeline 超過 ' + MAX_PIPELINE + ' 步，只跑前面的');
        pipeline = pipeline.slice(0, MAX_PIPELINE);
    }

    for (const step of pipeline) {
        const on = step.on || 'then';

        if ((on === 'then' && failed) || (on === 'catch' && !failed)) {
            continue;
        }

        if (!hasAction(step.fn)) {
            warn('linker：沒有註冊的動作 ' + step.fn);
            failed = true;
            continue;
        }

        try {
            await runAction(step.fn, step.args || {}, context);
        } catch (error) {
            failed = true;
            reportError(error, { request: { fn: step.fn } });
        }
    }
}
