/**
 * CGEvent / renderBlade 的錯誤回報層。
 *
 * 目標是讓「注入點壞掉」這件事一眼看得出來，而不是留下一塊空白或一行
 * 「HTTP 500」。三個管道：
 *
 *   1. console 分組輸出：訊息、觸發元素、請求內容、伺服器 stack trace、JS stack
 *   2. 注入點就地顯示錯誤卡（僅 debug 模式），不會讓版面靜靜留白
 *   3. document 上發 cg:error 事件，方便接到自己的監控
 *
 * debug 模式由 layout 的 <meta name="app-debug"> 決定，對齊後端 APP_DEBUG。
 */

const meta = (name) => {
    const el = document.querySelector('meta[name="' + name + '"]');
    return el ? el.getAttribute('content') : '';
};

/** 後端 APP_DEBUG 為真時才輸出細節，正式環境只留一行 console.error */
export const isDebug = () => meta('app-debug') === '1';

/** 元素的簡短定位字串，console 裡比 [object HTMLButtonElement] 好認 */
function describe(element) {
    if (!element || !element.tagName) {
        return '(no element)';
    }

    const id = element.id ? '#' + element.id : '';
    const cls = element.className && typeof element.className === 'string'
        ? '.' + element.className.trim().split(/\s+/).join('.')
        : '';

    return element.tagName.toLowerCase() + id + cls;
}

/** Laravel 在 APP_DEBUG=true 時回的 JSON 例外結構 */
function serverTrace(server) {
    if (!server || !Array.isArray(server.trace)) {
        return [];
    }

    // vendor 的框架層對除錯沒幫助，往下找到第一段專案內的呼叫
    return server.trace
        .filter((frame) => frame.file && !frame.file.includes('/vendor/'))
        .slice(0, 8)
        .map((frame) => ({
            file: frame.file.replace(/^.*?\/(app|routes|resources|database)\//, '$1/'),
            line: frame.line,
            call: [frame.class, frame.type, frame.function].filter(Boolean).join(''),
        }));
}

/**
 * 統一回報入口。
 *
 *   window.cgReport(error, { scope: 'renderBlade', element, request })
 */
export function report(error, context = {}) {
    const scope = context.scope || 'CG';
    const label = scope + ' 失敗：' + (error?.message || error);

    // 正式環境不攤開細節，避免把伺服器路徑印在使用者的 console
    if (!isDebug()) {
        console.error(label);
    } else {
        /* eslint-disable no-console */
        console.group('%c' + label, 'color:#dc2626;font-weight:600');

        if (context.element) {
            console.log('觸發元素', describe(context.element), context.element);
        }

        if (context.request) {
            console.log('請求', context.request);
        }

        if (error?.errors) {
            console.log('驗證錯誤', error.errors);
        }

        const server = error?.server;

        if (server) {
            console.log(
                '伺服器例外 %c%s',
                'color:#b91c1c',
                server.exception || '(unknown)'
            );
            console.log('位置', server.file + ':' + server.line);

            const frames = serverTrace(server);
            if (frames.length && console.table) {
                console.table(frames);
            }
        }

        if (error?.stack) {
            console.log('JS stack\n' + error.stack);
        }

        console.groupEnd();
        /* eslint-enable no-console */
    }

    document.dispatchEvent(new CustomEvent('cg:error', {
        detail: { scope, error, context },
        bubbles: true,
    }));

    return error;
}

/**
 * 注入失敗時在目標容器留下可見的痕跡。
 * 空白最難查——使用者只會說「沒反應」。
 */
export function renderErrorCard(host, error, context = {}) {
    if (!host || !isDebug()) {
        return;
    }

    const server = error?.server;

    const card = document.createElement('div');
    card.className = 'cg-error-card';
    card.setAttribute('role', 'alert');

    const line = (label, value) => {
        if (!value) {
            return '';
        }
        const p = document.createElement('p');
        p.className = 'cg-error-card-line';
        p.textContent = label + '：' + value;
        return p.outerHTML;
    };

    card.innerHTML =
        '<p class="cg-error-card-title">' + (context.scope || 'renderBlade') + ' 注入失敗</p>'
        + line('訊息', error?.message)
        + line('例外', server?.exception)
        + line('位置', server ? server.file + ':' + server.line : '')
        + '<p class="cg-error-card-hint">細節見 console（此區塊僅在 APP_DEBUG=true 顯示）</p>';

    host.innerHTML = '';
    host.appendChild(card);
}

/** 把未攔截的錯誤也導進同一條管道 */
window.addEventListener('unhandledrejection', (e) => {
    if (e.reason && e.reason.cgReported) {
        return;
    }
    report(e.reason, { scope: 'unhandled' });
});

window.cgReport = report;
window.cgDebug = isDebug;

export default report;
