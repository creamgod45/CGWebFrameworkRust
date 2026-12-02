/**
 * CGEvent — 前端事件原型基底
 *
 * 子類別以 Object.create(CGEvent.prototype) 繼承，
 * 覆寫 before() / handle() / after() / onError()，
 * 再用 CGEvent.register() 註冊到 window.CGEvents。
 *
 * Blade 端以 window.fireEvent('login', this.parentElement) 觸發。
 */
function CGEvent(name) {
    this.name = name || this.constructor.eventName || '';
    this.element = null;
    this.booted = false;
    this.throttleTimer = null;
}

/** 註冊後只跑一次；重新整理後把還沒過期的鎖定還原回畫面 */
CGEvent.prototype.init = function () {
    const until = this.throttledUntil();

    if (until) {
        document
            .querySelectorAll('[data-cg-event="' + this.name + '"]')
            .forEach((element) => this.applyThrottle(element, until));
    }

    return this;
};

/** 回傳 false 可中止此次事件 */
CGEvent.prototype.before = function (element) {
    return true;
};

/** 子類別必須覆寫 */
CGEvent.prototype.handle = function (element, payload) {
    throw new Error('CGEvent[' + this.name + '] 未實作 handle()');
};

CGEvent.prototype.after = function (element, result) {
    return result;
};

/** onError 的預設實作在下方「錯誤顯示」區塊 */

/**
 * 樣板方法：before -> handle -> after，任何一段丟錯走 onError。
 * 一律回傳 Promise，子類別可同步或非同步。
 */
CGEvent.prototype.fire = function (element, payload) {
    this.element = element || null;

    // 冷卻中直接擋下，不進 before/handle。放在這裡子類別覆寫 before 也擋得到。
    const until = this.throttledUntil();

    if (until) {
        this.applyThrottle(element, until);
        return Promise.resolve(null);
    }

    return Promise.resolve()
        .then(function () {
            return this.before(element, payload);
        }.bind(this))
        .then(function (ok) {
            if (ok === false) {
                return null;
            }
            return this.handle(element, payload);
        }.bind(this))
        .then(function (result) {
            return this.after(element, result);
        }.bind(this))
        .catch(function (error) {
            return this.onError(element, error);
        }.bind(this));
};

/* ------------------------------------------------------------------ */
/* 共用工具                                                             */
/* ------------------------------------------------------------------ */

CGEvent.prototype.csrfToken = function () {
    const meta = document.querySelector('meta[name="csrf-token"]');
    return meta ? meta.getAttribute('content') : '';
};

/** 由觸發元素往上找最近的 form */
CGEvent.prototype.form = function (element) {
    if (!element) {
        return null;
    }
    if (element.tagName === 'FORM') {
        return element;
    }
    return element.closest('form');
};

/** 把 form 內的欄位收成 FormData，並補上 CSRF */
CGEvent.prototype.payload = function (form) {
    const data = form ? new FormData(form) : new FormData();
    if (!data.has('_token')) {
        data.append('_token', this.csrfToken());
    }
    return data;
};


/**
 * 讓 FileDrop 的 guard 有機會擋下送出。
 *
 * guard 掛在 form 的 submit（capture 階段），但用 CGEvent 送出的表單
 * 走的是 fetch，根本不會有原生 submit 事件，guard 等於沒作用。
 * 這裡手動派一個可取消的 submit —— 對 form 派事件不會觸發真正的送出，
 * 只是讓已註冊的 handler 有機會 preventDefault()。
 *
 * @returns {boolean} false 表示被擋下來了，不要送
 */
CGEvent.prototype.guardSubmit = function (form) {
    if (!form) {
        return true;
    }

    return form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
};

/** 送出 form，Laravel redirect、422、429 都能處理 */
CGEvent.prototype.post = function (url, data) {
    return fetch(url, {
        method: 'POST',
        body: data,
        credentials: 'same-origin',
        headers: {
            'X-CSRF-TOKEN': this.csrfToken(),
            'X-Requested-With': 'XMLHttpRequest',
            'Accept': 'application/json, text/html;q=0.9',
        },
    }).then(function (response) {
        if (response.status === 422) {
            return response.json().then(function (body) {
                const error = new Error('validation');
                error.name = 'ValidationError';
                error.errors = body.errors || {};
                throw error;
            });
        }
        if (response.status >= 500) {
            // 帶出 Laravel 的例外結構，debug.js 會把 stack trace 攤開
            return response.json().catch(() => ({})).then(function (body) {
                const error = new Error(body.message || ('HTTP ' + response.status));
                error.name = 'ServerError';
                error.status = response.status;

                if (body.exception) {
                    error.server = {
                        exception: body.exception,
                        file: body.file,
                        line: body.line,
                        trace: body.trace,
                    };
                }

                throw error;
            });
        }
        if (response.status === 429) {
            // throttle 中介層與 RateLimiter 都會回 429，Retry-After 是剩餘秒數
            const retryAfter = parseInt(response.headers.get('Retry-After') || '', 10);

            return response.json().catch(() => ({})).then(function (body) {
                const error = new Error(body.message || 'throttled');
                error.name = 'ThrottleError';
                error.retryAfter = Number.isNaN(retryAfter) ? null : retryAfter;
                throw error;
            });
        }
        if (!response.ok) {
            throw new Error('HTTP ' + response.status);
        }
        return response;
    });
};

/** 防連點：事件執行期間鎖住觸發按鈕 */
CGEvent.prototype.lock = function (element, locked) {
    if (element && 'disabled' in element) {
        element.disabled = !!locked;
    }
};

/* ------------------------------------------------------------------ */
/* 節流鎖定（localStorage）                                             */
/*                                                                     */
/* 注意：這只是 UI，使用者清掉 localStorage 就解鎖。真正的限制在伺服器，    */
/* 這裡的目的是重新整理後不會又送一次必定失敗的請求。                      */
/* ------------------------------------------------------------------ */

/** 預設冷卻秒數：伺服器沒回 Retry-After 時用 */
CGEvent.DEFAULT_RETRY_AFTER = 60;

CGEvent.prototype.throttleStorageKey = function () {
    return 'cg:throttle:' + this.name;
};

/** 回傳解鎖時間戳（毫秒），沒鎖或已過期回 0 */
CGEvent.prototype.throttledUntil = function () {
    try {
        const raw = window.localStorage.getItem(this.throttleStorageKey());

        if (!raw) {
            return 0;
        }

        const until = parseInt(JSON.parse(raw).until, 10);

        if (!until || until <= Date.now()) {
            this.clearThrottle();
            return 0;
        }

        return until;
    } catch (e) {
        // localStorage 被停用或內容壞掉，當作沒鎖
        return 0;
    }
};

CGEvent.prototype.setThrottle = function (seconds) {
    const until = Date.now() + Math.max(1, seconds) * 1000;

    try {
        window.localStorage.setItem(
            this.throttleStorageKey(),
            JSON.stringify({ until: until })
        );
    } catch (e) {
        // 無痕模式寫不進去也不影響本次鎖定
    }

    return until;
};

CGEvent.prototype.clearThrottle = function () {
    try {
        window.localStorage.removeItem(this.throttleStorageKey());
    } catch (e) {
        // 忽略
    }
};

/** 鎖住整張表單的可輸入元素，並用 title 說明原因 */
CGEvent.prototype.lockForm = function (form, locked, reason) {
    if (!form) {
        return;
    }

    form.querySelectorAll('input, select, textarea, button').forEach(function (control) {
        if (control.type === 'hidden') {
            return;
        }

        control.disabled = !!locked;

        if (locked) {
            // disabled 元素不會觸發 title 的 tooltip，所以外層也標一份
            control.setAttribute('title', reason);
            control.setAttribute('aria-disabled', 'true');
            if (control.parentElement) {
                control.parentElement.setAttribute('title', reason);
            }
        } else {
            control.removeAttribute('title');
            control.removeAttribute('aria-disabled');
            if (control.parentElement) {
                control.parentElement.removeAttribute('title');
            }
        }
    });
};

/** 套用鎖定：寫提示、每秒倒數、時間到自動解鎖 */
CGEvent.prototype.applyThrottle = function (element, until) {
    const form = this.form(element);

    if (!form) {
        this.lock(element, true);
        return;
    }

    let alert = form.querySelector('[data-cg-error="_throttle"]');

    if (!alert) {
        alert = document.createElement('div');
        alert.className = 'form-error-alert';
        alert.setAttribute('data-cg-error', '_throttle');
        alert.setAttribute('role', 'alert');
        alert.setAttribute('aria-live', 'polite');
        form.prepend(alert);
    }

    if (this.throttleTimer) {
        clearInterval(this.throttleTimer);
    }

    const tick = () => {
        const left = Math.ceil((until - Date.now()) / 1000);

        if (left <= 0) {
            clearInterval(this.throttleTimer);
            this.throttleTimer = null;
            this.clearThrottle();
            this.lockForm(form, false);
            alert.remove();
            return;
        }

        const message = window.__('view.validation.throttle', {
            seconds: left,
            minutes: Math.ceil(left / 60),
        });

        alert.textContent = message;
        this.lockForm(form, true, message);
    };

    tick();
    this.throttleTimer = setInterval(tick, 1000);
};

/* ------------------------------------------------------------------ */
/* 錯誤顯示                                                             */
/* ------------------------------------------------------------------ */

CGEvent.prototype.clearErrors = function (form) {
    if (!form) {
        return;
    }
    form.querySelectorAll('[aria-invalid="true"]').forEach(function (input) {
        input.removeAttribute('aria-invalid');
    });
    form.querySelectorAll('[data-cg-error]').forEach(function (node) {
        node.remove();
    });
};

/** 欄位層錯誤：422 的 errors 直接餵進來 */
CGEvent.prototype.renderErrors = function (form, errors) {
    if (!form || !errors) {
        return;
    }

    const self = this;

    Object.keys(errors).forEach(function (field) {
        const input = form.querySelector('[name="' + field + '"]');
        const message = Array.isArray(errors[field]) ? errors[field][0] : errors[field];

        if (!input) {
            // 沒有對應欄位的錯誤（例如 throttle）退回表單層顯示
            self.renderFormError(form, message);
            return;
        }

        input.setAttribute('aria-invalid', 'true');

        const hint = document.createElement('span');
        hint.className = 'form-input-error';
        hint.setAttribute('data-cg-error', field);
        hint.textContent = message;
        input.insertAdjacentElement('afterend', hint);
    });

    form.dispatchEvent(new CustomEvent('cg:error', {
        detail: { event: this.name, errors: errors },
        bubbles: true,
    }));
};

/** 表單層錯誤：不屬於任何欄位的訊息，例如 429 */
CGEvent.prototype.renderFormError = function (form, message) {
    if (!form || !message) {
        return;
    }

    const alert = document.createElement('div');
    alert.className = 'form-error-alert';
    alert.setAttribute('data-cg-error', '_form');
    alert.setAttribute('role', 'alert');
    alert.textContent = message;

    form.prepend(alert);
};

/**
 * 預設錯誤處理：422 標欄位、429 顯示限制訊息並在冷卻結束前鎖住按鈕。
 * 子類別覆寫時記得呼叫 CGEvent.prototype.onError.call(this, ...)。
 */
CGEvent.prototype.onError = function (element, error) {
    const form = this.form(element);

    if (error && error.name === 'ThrottleError') {
        const seconds = error.retryAfter > 0
            ? error.retryAfter
            : CGEvent.DEFAULT_RETRY_AFTER;

        // 存進 localStorage，重新整理後仍然鎖著
        this.applyThrottle(element, this.setThrottle(seconds));

        return null;
    }

    this.lock(element, false);

    if (error && error.name === 'ValidationError') {
        this.renderErrors(form, error.errors);
        return null;
    }

    // 統一走回報層：console 分組、伺服器 stack trace、cg:error 事件
    if (window.cgReport) {
        window.cgReport(error, { scope: 'CGEvent[' + this.name + ']', element: element });
        if (error) {
            error.cgReported = true;
        }
    } else {
        console.error('CGEvent[' + this.name + '] 失敗', error);
    }

    return null;
};

/* ------------------------------------------------------------------ */
/* 註冊表與派送                                                         */
/* ------------------------------------------------------------------ */

window.CGEvent = CGEvent;
window.CGEvents = window.CGEvents || [];

/** 已實例化的事件，依名稱快取，init() 只會跑一次 */
const instances = new Map();

/** 註冊事件建構子；建構子需有靜態 eventName */
CGEvent.register = function (constructor) {
    if (!constructor.eventName) {
        throw new Error('事件建構子缺少 static eventName');
    }
    if (window.CGEvents.indexOf(constructor) === -1) {
        window.CGEvents.push(constructor);
    }
    return constructor;
};

CGEvent.find = function (name) {
    return window.CGEvents.find(function (constructor) {
        return constructor.eventName === name;
    }) || null;
};

/** 取得（必要時建立並 init）事件實例 */
CGEvent.make = function (name) {
    if (instances.has(name)) {
        return instances.get(name);
    }

    const constructor = CGEvent.find(name);
    if (!constructor) {
        return null;
    }

    const instance = new constructor();
    instance.init();
    instance.booted = true;
    instances.set(name, instance);

    return instance;
};

/**
 * 綁定 root 底下所有 [data-cg-event]。
 * 動態插入的 HTML 要再呼叫一次，已綁過的會被 data-cg-bound 跳過。
 */
CGEvent.bind = function (root) {
    (root || document).querySelectorAll('[data-cg-event]').forEach((element) => {
        if (element.dataset.cgBound === '1') {
            return;
        }

        const isFormControl = ['SELECT', 'INPUT', 'TEXTAREA'].includes(element.tagName);
        const type = element.dataset.cgOn || (isFormControl ? 'change' : 'click');

        element.addEventListener(type, (e) => {
            e.preventDefault();
            window.fireEvent(element.dataset.cgEvent, element);
        });

        element.dataset.cgBound = '1';
    });
};

/** 啟動所有已註冊事件 */
CGEvent.boot = function () {
    window.CGEvents.forEach(function (constructor) {
        CGEvent.make(constructor.eventName);
    });
};

/**
 * 全域觸發入口，Blade 的 onclick 直接呼叫。
 * @returns {Promise<*>}
 */
window.fireEvent = function (name, element, payload) {
    const instance = CGEvent.make(name);

    if (!instance) {
        console.warn('未註冊的事件：' + name);
        return Promise.resolve(null);
    }

    return instance.fire(element, payload);
};

export default CGEvent;
