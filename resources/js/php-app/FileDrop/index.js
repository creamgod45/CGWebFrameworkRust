import FileDrop from './FileDrop.js';

/**
 * 啟動器。
 *
 * 實例存在模組作用域的 WeakMap，不掛 window ——
 * 外部要拿到實例是透過 DOM 事件的 detail.instance，
 * 或監聽 cg:filedrop:ready 自己保存參照。
 */
const instances = new WeakMap();

export function boot(root = document) {
    root.querySelectorAll('[data-filedrop]').forEach((node) => {
        if (instances.has(node)) {
            return;
        }

        const instance = new FileDrop(node);

        instances.set(node, instance);

        node.dispatchEvent(new CustomEvent('cg:filedrop:ready', {
            detail: { instance },
            bubbles: true,
        }));
    });
}

export function instanceOf(node) {
    return instances.get(node) || null;
}

// render-blade 插進來的內容也要啟動
document.addEventListener('cg:rendered', (e) => {
    const root = e.detail?.root;

    if (root && root.querySelectorAll) {
        boot(root);
    }
});

window.addEventListener('DOMContentLoaded', () => boot(document));

export default boot;
