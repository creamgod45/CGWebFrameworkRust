import CGEvent from '../../cg/Events/Event.js';

/**
 * LoginEvent — 登入表單送出
 *
 * 觸發：<button data-cg-event="login">
 * 422 / 429 的顯示邏輯都在 CGEvent 基底，這裡只管送出前檢查與成功後導向。
 */
function LoginEvent() {
    CGEvent.call(this, LoginEvent.eventName);
}

LoginEvent.eventName = 'login';

// Prototype 與繼承
LoginEvent.prototype = Object.create(CGEvent.prototype);
LoginEvent.prototype.constructor = LoginEvent;

/** 送出前檢查：username / email 至少一個，password 必填 */
LoginEvent.prototype.before = function (element) {
    const form = this.form(element);

    if (!form) {
        console.warn('LoginEvent：找不到 form');
        return false;
    }

    this.clearErrors(form);

    const data = new FormData(form);
    const value = (key) => (data.get(key) || '').toString().trim();

    const errors = {};

    if (!value('username') && !value('email')) {
        errors.email = window.__('view.validation.account');
    }
    if (!value('password')) {
        errors.password = window.__('view.validation.password');
    }

    if (Object.keys(errors).length > 0) {
        this.renderErrors(form, errors);
        return false;
    }

    return true;
};

LoginEvent.prototype.handle = function (element) {
    const form = this.form(element);

    this.lock(element, true);

    return this.post(form.action, this.payload(form));
};

/** 成功：跟隨 Laravel 的 redirect */
LoginEvent.prototype.after = function (element, response) {
    this.lock(element, true);

    if (!response) {
        this.lock(element, false);
        return null;
    }

    if (response.redirected) {
        window.location.assign(response.url);
        return response;
    }

    return response.json()
        .then(function (body) {
            if (body && body.redirect) {
                window.location.assign(body.redirect);
            }
            return body;
        })
        .catch(function () {
            window.location.reload();
            return null;
        });
};

/**
 * 範例：JS 本地渲染的 toast。
 * 帳密錯誤時除了欄位標紅，再補一則不打伺服器的提示。
 */
LoginEvent.prototype.onError = function (element, error) {
    if (error && error.name === 'ValidationError') {
        window.notify.toast(window.__('auth.failed'), (t) => t.danger().timeout(5000));
    }

    // 429 的鎖定與倒數仍交給基底處理
    return CGEvent.prototype.onError.call(this, element, error);
};

CGEvent.register(LoginEvent);

export default LoginEvent;
