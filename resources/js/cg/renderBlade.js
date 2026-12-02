import { endpoint } from './endpoints.js';
import CGEvent from './Events/Event.js';
import { report, renderErrorCard } from './debug.js';
import { start as progressStart, done as progressDone, reset as progressReset } from './progress.js';
import bindState from './stateBind.js';
import { permit } from './renderObject.js';
import { pushPage } from './pageHistory.js';
import { withRenderToken } from './renderToken.js';

/**
 * renderBlade — 向伺服器要一段 Blade 片段並放進畫面
 *
 * 這支函式不掛 window，只在 bundle 內部 import。頁面要觸發渲染只有宣告式一條路，
 * 而且要先被授權（見 renderObject.js）：
 *
 *   <section data-render-blade-object="customerPanel" data-render-allow="render">
 *       <button data-cg-event="renderBlade"
 *               data-render-name="App\\Http\\Controllers\\CustomerController"
 *               data-render-method="components"
 *               data-render-target="#customer-panel"
 *               data-param-id="1">開啟</button>
 *   </section>
 *
 * 放進畫面後會做三件事，這是「載入後 JS 仍能運作」的關鍵：
 *   1. 重建 <script> 節點 —— innerHTML 塞進去的 script 瀏覽器不會執行
 *   2. 對新節點呼叫 CGEvent.bind() —— 讓 data-cg-event 重新生效
 *   3. 對新節點呼叫 bindState() —— 讓 data-state-* 重新生效
 *
 * 狀態（state.js）同樣不在 window 上，也不會併進這個請求。
 */

const meta = (name) => {
    const el = document.querySelector('meta[name="' + name + '"]');
    return el ? el.getAttribute('content') : '';
};

const setMeta = (name, value) => {
    const el = document.querySelector('meta[name="' + name + '"]');
    if (el) {
        el.setAttribute('content', value);
    }
};

/**
 * innerHTML 插入的 <script> 不會執行（HTML 規格如此）。
 * 複製成新節點才會跑，順序保持原樣。
 */
function runScripts(root) {
    if (!root) {
        return;
    }

    root.querySelectorAll('script').forEach((old) => {
        const script = document.createElement('script');

        Array.from(old.attributes).forEach((attr) => {
            script.setAttribute(attr.name, attr.value);
        });

        script.textContent = old.textContent;
        old.replaceWith(script);
    });
}

/** 插入後的共同收尾：跑 script、重新綁事件、通知頁面 */
function activate(root, payload) {
    // 片段內的 inline script 用 window.cgRenderRoot 定位自己。
    // shadow DOM 裡 document.getElementById / currentScript 都拿不到東西，
    // 這是唯一在四種 method 下都成立的方式。
    //
    // 這是 inline script 唯一拿得到的東西：只有它自己那段 DOM。
    // renderBlade 與狀態都不在 window 上，片段要做什麼都得走宣告式屬性。
    window.cgRenderRoot = root;

    try {
        runScripts(root);
    } finally {
        window.cgRenderRoot = null;
    }

    CGEvent.bind(root);

    // data-state-* 綁定。排在 script 之後：片段自己在 inline script 裡改過的
    // DOM 會被這裡讀到，順序相反的話畫面會先閃一次舊值
    bindState(root);

    // 插進來的內容可能還有自動渲染容器
    renderBladeAuto(root);

    document.dispatchEvent(new CustomEvent('cg:rendered', {
        // payload 先展開：root 是本地算出來的，不讓伺服器回傳同名欄位蓋掉。
        // detail 不帶狀態物件 —— 這個事件任何人都聽得到，帶了等於開後門。
        detail: { ...payload, root: root },
        bubbles: true,
    }));

    return root;
}

/** data-param-xxx="1" → params[xxx]=1 */
function paramsOf(element) {
    const params = {};

    Object.keys(element.dataset).forEach((key) => {
        if (key.startsWith('param') && key !== 'param') {
            const name = key.slice(5);
            params[name.charAt(0).toLowerCase() + name.slice(1)] = element.dataset[key];
        }
    });

    return params;
}

/**
 * 頁面載入時自動渲染的容器：
 *
 *   <div id="x" data-render-auto
 *        data-render-name="App\Http\Controllers\CustomerController"
 *        data-param-id="3" data-param-mode="detail"></div>
 *
 * 需要 id，因為 renderBlade 是靠 CSS 選擇器決定插入位置。
 * 渲染完成後移除 data-render-auto，避免巢狀內容被重複觸發。
 *
 * 容器一樣要在允許 render 的 data-render-blade-object 裡面，否則不動作。
 */
export function renderBladeAuto(root) {
    const hosts = (root || document).querySelectorAll('[data-render-auto]');

    return Promise.all(Array.from(hosts).map((host) => {
        if (!host.id) {
            console.warn('renderBladeAuto：容器需要 id', host);
            return Promise.resolve(null);
        }

        if (!permit(host, 'render').ok) {
            // permit() 已經說明拒絕原因。把屬性拿掉，免得每次插入內容都再吵一次
            host.removeAttribute('data-render-auto');
            return Promise.resolve(null);
        }

        host.removeAttribute('data-render-auto');

        return renderBlade({
            name: host.dataset.renderName,
            method: host.dataset.renderMethod || 'components',
            target: '#' + host.id,
            params: paramsOf(host),
            element: host,
        }).catch(() => {
            // renderBlade 內部已經回報並在容器留下錯誤卡，這裡只是不讓
            // Promise.all 因為單一容器失敗就整個 reject
            return null;
        });
    }));
}

function resolveTarget(target) {
    if (!target) {
        return null;
    }
    return typeof target === 'string' ? document.querySelector(target) : target;
}

/* 片段指紋 ------------------------------------------------------------- */

/**
 * 注入點 → { signature, fingerprint }
 *
 * 指紋是**伺服器發的不透明 token**，這一支不算 hash，只負責存與回送。
 * 兩邊各自實作演算法的話換一邊就壞，而且症狀是「永遠不會 unchanged」——
 * 白白多送 HTML，沒有人會發現。
 *
 * 為什麼 key 是元素而不是選擇器字串：同一個 #list 可能先後被不同的
 * name / params 填。用 WeakMap 存在元素上，任何一次別的渲染都會覆蓋
 * 這一筆，下次就不會拿舊指紋去問。元素被換掉時也自動回收。
 *
 * signature 是第二道保險：元素一樣但這次要的東西不一樣（換了篩選條件）
 * 就不送指紋，一定拿完整回應。少了它，換條件卻收到 unchanged，畫面會
 * 停在舊資料上而且不會報錯。
 */
const fingerprints = new WeakMap();

/** target|name|method|params —— 只要有一項不同就視為另一次渲染 */
function signatureOf(config) {
    return [
        String(config.target || ''),
        String(config.name || ''),
        config.method || 'components',
        JSON.stringify(config.params || {}),
    ].join('|');
}

function knownFingerprint(host, signature) {
    const entry = host ? fingerprints.get(host) : null;

    return entry && entry.signature === signature ? entry.fingerprint : '';
}

function toastContainer() {
    let container = document.querySelector('.cg-toast-container');

    if (!container) {
        container = document.createElement('div');
        container.className = 'cg-toast-container';
        document.body.appendChild(container);
    }

    return container;
}

/** 四種放置方式 */
const placers = {
    /** 整頁替換 body */
    page(html) {
        document.body.innerHTML = html;
        return document.body;
    },

    /** 換掉 target 的內容 */
    components(html, target) {
        const host = resolveTarget(target);

        if (!host) {
            console.warn('renderBlade：components 需要有效的 target');
            return null;
        }

        host.innerHTML = html;
        return host;
    },

    /** 疊加到右下角，預設 6 秒後自己收掉 */
    toast(html, target, options) {
        const node = document.createElement('div');
        node.className = 'cg-toast';
        node.setAttribute('role', 'status');
        node.innerHTML = html;

        toastContainer().appendChild(node);

        const timeout = Number(options.timeout) || 6000;
        if (timeout > 0) {
            setTimeout(() => node.remove(), timeout);
        }

        return node;
    },

    /** 塞進 shadow root：外面的 CSS 進不來，裡面的選擇器也漏不出去 */
    isolated(html, target) {
        const host = resolveTarget(target) || document.body.appendChild(document.createElement('div'));

        const shadow = host.shadowRoot || host.attachShadow({ mode: 'open' });
        shadow.innerHTML = html;

        return shadow;
    },
};

/**
 * 只在 bundle 內部流通。頁面要觸發渲染只有一條路：
 * 在允許 render 的 data-render-blade-object 裡放 data-cg-event="renderBlade"
 * 或 data-render-auto。
 */
export function renderBlade(options) {
    const config = options || {};
    const method = config.method || 'components';

    if (!placers[method]) {
        return Promise.reject(new Error('renderBlade：不支援的 method ' + method));
    }

    const body = new FormData();
    body.append('name', config.name || '');
    body.append('method', method);
    body.append('_token', meta('csrf-token'));

    if (config.target) {
        body.append('target', String(config.target));
    }

    /*
     * 這個片段代表哪一頁。
     *
     * page 模式是「要換去的那一頁」，其餘模式是「現在所在的這一頁」——
     * 所以一律要送，不能只在 page 模式送。伺服器用它做兩件事：
     *   1. 選單的 isActive（實際處理請求的路由是 renderBlade，反解不出來）
     *   2. 分頁連結的基準網址（不送的話 links() 會產出 /render-blade?page=2）
     */
    body.append('url', String(config.url || window.location.href));

    Object.entries(config.params || {}).forEach(([key, value]) => {
        body.append('params[' + key + ']', value === null ? '' : String(value));
    });

    // 目標容器標記忙碌中，輔助技術與 CSS 都用得到
    const busyHost = resolveTarget(config.target);
    if (busyHost) {
        busyHost.setAttribute('aria-busy', 'true');
    }

    /*
     * 帶上這個注入點上一次收到的指紋。伺服器算出來一樣就只回
     * { unchanged: true }，HTML 不會再送一次。
     *
     * 只有 components 有指紋（見 RenderBladeController::fingerprint）——
     * toast 每次都要長出新節點，跳過等於通知不見了。
     */
    const signature = signatureOf(config);
    const known = knownFingerprint(busyHost, signature);

    // fresh/force 表示呼叫者需要重新掛載元件，不只需要相同 HTML。
    // 不送舊指紋，伺服器便會回完整內容，activate() 也會重新執行。
    if (known && !config.force) {
        body.append('fingerprint', known);
    }

    progressStart();

    return withRenderToken((key) => {
        body.set('key', key);

        return fetch(endpoint('render'), {
            method: 'POST',
            body: body,
            credentials: 'same-origin',
            headers: {
                'X-CSRF-TOKEN': meta('csrf-token'),
                'X-Requested-With': 'XMLHttpRequest',
                Accept: 'application/json',
            },
        })
            .then((response) => {
                if (response.ok) {
                    return response.json();
                }

                // 非 2xx 一律解析 body。Laravel 在 APP_DEBUG=true 會回
                // { message, exception, file, line, trace }，那是最有價值的線索
                return response.json().catch(() => ({})).then((body) => {
                    const error = new Error(
                        body.message || ('renderBlade HTTP ' + response.status)
                    );

                    error.status = response.status;

                    if (response.status === 422) {
                        error.name = 'ValidationError';
                        error.errors = body.errors || {};
                        error.message = 'renderBlade 驗證失敗：'
                            + Object.values(body.errors || {}).flat().join(' / ');
                    } else if (body.exception) {
                        error.name = 'ServerError';
                        error.server = {
                            exception: body.exception,
                            file: body.file,
                            line: body.line,
                            trace: body.trace,
                        };
                    }

                    throw error;
                });
            })
            .then((payload) => {
                // token 一次性，伺服器已經換過，這裡跟上；排隊中的下一個請求等的就是這一步。
                // unchanged 也一樣有換，所以這一段要在分岔之前
                if (payload.key) {
                    setMeta('render-token', payload.key);
                }

                return payload;
            });
    })
        .then((payload) => {
            if (payload.fingerprint && busyHost) {
                fingerprints.set(busyHost, { signature: signature, fingerprint: payload.fingerprint });
            }

            /*
             * 內容跟畫面上那份一樣：什麼都不做。
             *
             * 特別是**不能跑 activate()** —— 裡面的 runScripts() 不是冪等的，
             * DOM 根本沒動卻把片段裡的 inline script 再執行一次，那是憑空
             * 製造 bug。bind 系列有 claim 保護是無害的，但既然沒動就整段跳過。
             *
             * 事件照發，帶 unchanged 旗標讓需要區分的人自己判斷。
             */
            if (payload.unchanged) {
                document.dispatchEvent(new CustomEvent('cg:rendered', {
                    detail: { ...payload, root: busyHost, unchanged: true },
                    bubbles: true,
                }));

                return busyHost;
            }

            const root = placers[method](payload.html, config.target, config);

            return activate(root, payload);
        })
        .finally(() => {
            progressDone();

            // page 模式把 body 換掉了，指示條節點也跟著消失，要重建
            if (method === 'page') {
                progressReset();
            } else if (busyHost && busyHost.isConnected) {
                busyHost.removeAttribute('aria-busy');
            }
        })
        .catch((error) => {
            // 統一回報：console 分組 + 注入點顯示錯誤卡 + cg:error 事件
            report(error, {
                scope: 'renderBlade',
                element: config.element || null,
                request: {
                    name: config.name,
                    method: method,
                    target: config.target,
                    params: config.params,
                },
            });

            renderErrorCard(resolveTarget(config.target), error, { scope: 'renderBlade' });

            // 標記過的錯誤不再被 unhandledrejection 重複回報
            error.cgReported = true;

            throw error;
        });
}

/**
 * page 模式換頁後的收尾：網址列與捲動位置。
 *
 * 少了這一段的症狀是「畫面換了但網址還停在原本那頁」：重新整理會回到
 * 舊頁、上一頁也失效、複製網址給別人看到的是另一個畫面。
 *
 * navigate.js 的 swapPage() 做的是同一件事 —— 那是給程式式呼叫用的
 * （customerView 之類的自訂事件），這裡是給宣告式的 @renderBlade 用的。
 * 兩條路徑都要有，否則只有寫過自訂事件的模組才更新得了網址。
 */
function afterPageSwap(element) {
    // 沒有 href 就沒有「要換到哪個網址」可言（例如按鈕觸發的整頁替換）
    pushPage(element.href);

    window.scrollTo({ top: 0 });
}

/**
 * 也註冊成 CGEvent，讓 HTML 直接宣告即可觸發 —— 但按鈕要待在允許 render 的
 * 物件裡面，否則按了只會在 console 看到拒絕原因：
 *
 *   <section data-render-blade-object="customerPanel" data-render-allow="render">
 *       <button data-cg-event="renderBlade"
 *               data-render-name="App\Http\Controllers\CustomerController"
 *               data-render-method="components"
 *               data-render-target="#panel">開啟</button>
 *   </section>
 */
function RenderBladeEvent() {
    CGEvent.call(this, RenderBladeEvent.eventName);
}

RenderBladeEvent.eventName = 'renderBlade';

RenderBladeEvent.prototype = Object.create(CGEvent.prototype);
RenderBladeEvent.prototype.constructor = RenderBladeEvent;

RenderBladeEvent.prototype.handle = function (element) {
    const data = element.dataset;
    const params = paramsOf(element);

    if (!permit(element, 'render').ok) {
        return Promise.resolve(null);
    }

    const method = data.renderMethod || 'components';
    const isPage = method === 'page';

    this.lock(element, true);

    return renderBlade({
        name: data.renderName,
        method: method,
        target: data.renderTarget,
        params: params,
        element: element,
        // page 模式要讓伺服器知道「換到哪一頁」，選單的 isActive 才會亮對
        url: isPage ? (element.href || window.location.href) : undefined,
    }).then((root) => {
        if (isPage) {
            afterPageSwap(element);
        }

        return root;
    }).finally(() => this.lock(element, false));
};

CGEvent.register(RenderBladeEvent);

export { bindState };

export default renderBlade;
