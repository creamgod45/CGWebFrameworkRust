import CGEvent from '../../cg/Events/Event.js';

/**
 * MaskEvent — 密碼欄位顯示 / 遮蔽切換
 *
 * 觸發：<button data-cg-event="mask" data-cg-target="<input id>">
 * 沒有 data-cg-target 時，退回找同一個 .form-input-mask 內的 input。
 */
function MaskEvent() {
    CGEvent.call(this, MaskEvent.eventName);
}

MaskEvent.eventName = 'mask';

// Prototype 與繼承
MaskEvent.prototype = Object.create(CGEvent.prototype);
MaskEvent.prototype.constructor = MaskEvent;

MaskEvent.prototype.target = function (element) {
    const id = element.dataset.cgTarget;

    if (id) {
        return document.getElementById(id);
    }

    const wrapper = element.closest('.form-input-mask');

    return wrapper ? wrapper.querySelector('input') : null;
};

MaskEvent.prototype.handle = function (element) {
    const input = this.target(element);

    if (!input) {
        console.warn('MaskEvent：找不到對應的 input');
        return null;
    }

    const revealed = input.type === 'text';

    input.type = revealed ? 'password' : 'text';

    const label = window.__(revealed
        ? 'view.components.password_show'
        : 'view.components.password_hide');

    element.setAttribute('aria-pressed', String(!revealed));
    element.setAttribute('aria-label', label);
    element.setAttribute('title', label);
    element.classList.toggle('is-revealed', !revealed);

    // 切換 type 會把游標丟到開頭，補回結尾
    if (document.activeElement === input) {
        try {
            const pos = input.value.length;
            input.setSelectionRange(pos, pos);
        } catch (e) {
            // 少數瀏覽器對 password 不支援 selection，忽略
        }
    }

    return input.type;
};

CGEvent.register(MaskEvent);

export default MaskEvent;
