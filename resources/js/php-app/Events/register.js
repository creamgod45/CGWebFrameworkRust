import CGEvent from '../../cg/Events/Event.js';

/**
 * RegisterEvent — 註冊表單送出
 *
 * 觸發：<button data-cg-event="register">
 * 422 / 429 的顯示邏輯都在 CGEvent 基底，這裡只管送出前檢查與成功後導向。
 */
function RegisterEvent() {
    CGEvent.call(this, RegisterEvent.eventName);
}

RegisterEvent.eventName = 'register';

// Prototype 與繼承
RegisterEvent.prototype = Object.create(CGEvent.prototype);
RegisterEvent.prototype.constructor = RegisterEvent;

/** 送出前檢查：註冊三個欄位都必填 */
RegisterEvent.prototype.before = function (element) {
    const form = this.form(element);

    if (!form) {
        console.warn('RegisterEvent：找不到 form');
        return false;
    }

    this.clearErrors(form);

    const data = new FormData(form);
    const value = (key) => (data.get(key) || '').toString().trim();

    const errors = {};

    if (!value('username')) {
        errors.username = window.__('view.validation.account');
    }
    if (!value('email')) {
        errors.email = window.__('view.validation.account');
    }
    if (!value('password')) {
        errors.password = window.__('view.validation.password');
    }
    if (!value('password_confirmation')) {
        errors.password_confirmation = window.__('view.validation.password_confirmation');
    }

    if (Object.keys(errors).length > 0) {
        this.renderErrors(form, errors);
        return false;
    }

    /**
     * 範例：render-blade 遠端渲染的 callout。
     * markup 由伺服器的 Blade 產生，動作回傳值用 await 接。
     * 確認過一次就放行，避免無限迴圈。
     */
    if (!this.confirmed) {
        window.notify
            .callout(window.__('view.notify.register_confirm', { email: value('email') }), (c) => c
                .warning()
                .title(window.__('view.components.register.button'))
                .target('#register-callout')
                .remote()
                .confirm()
                .cancel())
            .then((answer) => {
                if (answer.key === 'confirm') {
                    this.confirmed = true;
                    window.fireEvent('register', element);
                }
            });

        return false;
    }

    this.confirmed = false;

    return true;
};

RegisterEvent.prototype.handle = function (element) {
    const form = this.form(element);

    this.lock(element, true);

    return this.post(form.dataset.registerAction || form.action, this.payload(form));
};

/** 成功：跟隨 Laravel 的 redirect */
RegisterEvent.prototype.after = function (element, response) {
    this.lock(element, false);

    if (!response) {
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

CGEvent.register(RegisterEvent);

export default RegisterEvent;
