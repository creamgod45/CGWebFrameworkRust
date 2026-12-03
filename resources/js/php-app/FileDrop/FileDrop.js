import { ChunkUploader } from './uploader.js';
import * as preview from './preview.js';

/**
 * FileDrop 實例。一個容器一個。
 *
 * 沒有任何 window 全域：設定從容器內的 <script type="application/json"> 讀，
 * 對外互動走 DOM CustomEvent（cg:filedrop:*）。
 */

const STATUS = {
    IDLE: 'idle',
    INVALID: 'invalid',
    QUEUED: 'queued',
    UPLOADING: 'uploading',
    PAUSED: 'paused',
    FINALIZING: 'finalizing',
    DONE: 'done',
    FAILED: 'failed',
    CANCELLED: 'cancelled',
};

/** guard 會擋住送出的狀態 */
const BLOCKING = {
    strict: [STATUS.QUEUED, STATUS.UPLOADING, STATUS.FINALIZING, STATUS.PAUSED, STATUS.FAILED, STATUS.CANCELLED],
    pending: [STATUS.QUEUED, STATUS.UPLOADING, STATUS.FINALIZING, STATUS.PAUSED],
};

let sequence = 0;

const bytes = (value) => {
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    let size = Number(value) || 0;
    let unit = 0;

    while (size >= 1024 && unit < units.length - 1) {
        size /= 1024;
        unit += 1;
    }

    return (unit === 0 ? size : size.toFixed(1)) + ' ' + units[unit];
};

export class FileDrop {
    constructor(root) {
        this.root = root;
        this.settings = this.readSettings();
        this.items = [];
        this.active = 0;

        this.zone = root.querySelector('[data-filedrop-zone]');
        this.input = root.querySelector('[data-filedrop-file]');
        this.list = root.querySelector('[data-filedrop-list]');
        this.empty = root.querySelector('[data-filedrop-empty]');
        this.inputs = root.querySelector('[data-filedrop-inputs]');
        this.queueLabel = root.querySelector('[data-filedrop-queue]');
        this.startButton = root.querySelector('[data-filedrop-start]');
        this.template = root.querySelector('[data-filedrop-template]');

        this.bind();
        this.loadExisting();
        this.sync();
    }

    /** 設定從容器內的 JSON 讀，不經過 window */
    readSettings() {
        const node = this.root.querySelector('[data-filedrop-config]');

        try {
            return JSON.parse(node.textContent);
        } catch (e) {
            console.error('FileDrop：設定不是合法 JSON', e);
            return {};
        }
    }

    t(key, replace = {}) {
        const line = key.split('.').reduce(
            (carry, part) => (carry && typeof carry === 'object' ? carry[part] : null),
            this.settings.lang
        );

        if (typeof line !== 'string') {
            return key;
        }

        return Object.entries(replace).reduce(
            (carry, [name, value]) => carry.replaceAll(':' + name, value),
            line
        );
    }

    emit(name, detail) {
        this.root.dispatchEvent(new CustomEvent('cg:filedrop:' + name, {
            detail: { ...detail, instance: this },
            bubbles: true,
        }));

        // Blade 端用 on('complete', '...') 註冊的字串 hook
        const hook = (this.settings.hooks || {})[name];

        if (hook) {
            try {
                // eslint-disable-next-line no-new-func
                new Function('detail', 'instance', hook)(detail, this);
            } catch (e) {
                console.error('FileDrop hook[' + name + '] 失敗', e);
            }
        }
    }

    /* ------------------------------------------------------------ */
    /* 綁定                                                          */
    /* ------------------------------------------------------------ */

    bind() {
        // 可能有多顆：拖放區裡一顆、沒有拖放區時 footer 一顆
        this.root.querySelectorAll('[data-filedrop-browse]').forEach((button) => {
            button.addEventListener('click', () => this.input.click());
        });

        this.zone?.addEventListener('click', (e) => {
            if (e.target === this.zone) {
                this.input.click();
            }
        });

        this.zone?.addEventListener('keydown', (e) => {
            if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                this.input.click();
            }
        });

        this.input?.addEventListener('change', () => {
            this.add(Array.from(this.input.files || []));
            // 清空才能重選同一個檔案
            this.input.value = '';
        });

        /*
         * 拖放監聽掛在整個容器上，不是只掛拖放區。
         * dropzone 設成 false 或 auto 收起之後，使用者把檔案拖到清單區域
         * 一樣要收得到 —— 只有視覺提示會跟著拖放區一起消失。
         */
        ['dragenter', 'dragover'].forEach((type) => {
            this.root.addEventListener(type, (e) => {
                e.preventDefault();
                this.zone?.classList.add('is-dragging');
                this.root.classList.add('is-dragging');
            });
        });

        ['dragleave', 'drop'].forEach((type) => {
            this.root.addEventListener(type, (e) => {
                e.preventDefault();
                this.zone?.classList.remove('is-dragging');
                this.root.classList.remove('is-dragging');
            });
        });

        this.root.addEventListener('drop', (e) => {
            this.add(Array.from(e.dataTransfer?.files || []));
        });

        this.startButton?.addEventListener('click', () => this.startAll());

        // 項目上的操作用委派，項目是動態產生的
        this.list?.addEventListener('click', (e) => {
            const button = e.target.closest('[data-action]');

            if (!button) {
                return;
            }

            const item = this.items.find((i) => i.id === button.closest('[data-item]')?.dataset.item);

            if (item) {
                this.handleAction(button.dataset.action, item);
            }
        });

        this.list?.addEventListener('change', (e) => {
            const input = e.target.closest('[data-rename]');

            if (!input) {
                return;
            }

            const item = this.items.find((i) => i.id === input.closest('[data-item]')?.dataset.item);

            if (item) {
                item.displayName = input.value.trim() || item.file?.name || item.name;
            }
        });

        this.guardForm();
    }

    /**
     * 擋住表單送出。
     *
     * 用 capture 階段監聽 submit：在任何其他 submit handler 之前跑，
     * 所以原生送出、x-forms.submit 的 submit 屬性、CGEvent 的流程都擋得到。
     */
    guardForm() {
        const mode = this.settings.guard;

        if (!mode) {
            return;
        }

        const form = this.root.closest('form');

        if (!form) {
            return;
        }

        form.addEventListener('submit', (e) => {
            const blocked = this.blockingItems();

            if (blocked.length === 0) {
                return;
            }

            e.preventDefault();
            e.stopImmediatePropagation();

            const onlyFailed = blocked.every(
                (i) => i.status === STATUS.FAILED || i.status === STATUS.CANCELLED
            );

            const message = this.t(onlyFailed ? 'guard.blocked_failed' : 'guard.blocked');

            this.emit('blocked', { items: blocked, message });

            // notify 有載入就用它，沒有就退回原生提示
            if (window.notify) {
                window.notify.callout(message, (c) => c.warning().target('#' + this.root.id));
            } else {
                window.alert(message);
            }

            this.root.scrollIntoView({ behavior: 'smooth', block: 'center' });
        }, true);
    }

    blockingItems() {
        const states = BLOCKING[this.settings.guard] || BLOCKING.strict;

        return this.items.filter((item) => states.includes(item.status));
    }

    /* ------------------------------------------------------------ */
    /* 佇列                                                          */
    /* ------------------------------------------------------------ */

    /**
     * 加入檔案。
     *
     * 三個行為刻意分開處理：
     *   1. 單檔模式（maxFiles === 1）—— 新選的**取代**舊的，而不是拒絕。
     *      頭像那種情境，使用者選第二張圖的意思顯然是「換掉」，
     *      原本的「已經滿了」邏輯會讓元件看起來壞掉。
     *   2. 多檔一次選超量 —— 收下放得進去的，其餘明確告知，不靜默丟掉。
     *   3. 任何拒絕都要看得見。原本只 emit 事件，沒有人聽就等於沒發生。
     */
    async add(files) {
        if (files.length === 0) {
            return;
        }

        this.notice(null);

        // 1. 單檔模式：先清掉舊的（含伺服器上的）
        if (this.settings.maxFiles === 1 && this.items.length > 0) {
            for (const previous of [...this.items]) {
                await this.remove(previous);
            }
        }

        // 2. 只收放得下的數量
        const room = Math.max(0, this.settings.maxFiles - this.items.length);
        const accepted = files.slice(0, room);
        const dropped = files.length - accepted.length;

        if (dropped > 0) {
            const reason = this.t('errors.too_many', { max: this.settings.maxFiles });

            this.notice(reason);

            files.slice(room).forEach((file) => this.emit('rejected', { file, reason }));
        }

        accepted.forEach((file) => {
            const item = {
                id: 'fdi-' + (sequence += 1),
                file,
                name: file.name,
                displayName: file.name,
                size: file.size,
                status: STATUS.IDLE,
                progress: 0,
                error: null,
                attempts: 0,
                // 操作進行中的鎖，擋掉連點造成的重複請求
                locked: false,
                uploadId: null,
                token: null,
                offset: 0,
                serverId: null,
                uploader: null,
            };

            const failure = this.validate(item);

            item.status = failure ? STATUS.INVALID : STATUS.QUEUED;
            item.error = failure;

            this.items.push(item);
            this.renderItem(item);
            this.emit('added', { item });
        });

        this.sync();

        if (this.settings.behavior === 'auto') {
            this.pump();
        }
    }

    /**
     * 元件層級的提示（不屬於任何單一檔案）。
     *
     * 拒絕必須看得見 —— 只 emit 事件的話，沒有人監聽就等於什麼都沒發生，
     * 使用者的感受是「按了沒反應」。容器沒有提示欄位就自己補一個，
     * 手寫 HTML 的使用者不必為了這個改樣板。
     */
    notice(message) {
        let node = this.root.querySelector('[data-filedrop-notice]');

        if (!node) {
            if (!message) {
                return;
            }

            node = document.createElement('p');
            node.className = 'cg-filedrop-notice';
            node.setAttribute('data-filedrop-notice', '');
            node.setAttribute('role', 'status');
            node.setAttribute('aria-live', 'polite');

            this.list.before(node);
        }

        node.textContent = message || '';
        node.hidden = !message;
    }

    validate(item) {
        if (item.size > this.settings.maxSize) {
            return this.t('errors.too_large', { max: bytes(this.settings.maxSize) });
        }

        const accept = this.settings.accept || [];

        if (accept.length === 0) {
            return null;
        }

        const mime = item.file.type || '';
        const name = item.file.name.toLowerCase();

        const ok = accept.some((pattern) => {
            if (pattern.startsWith('.')) {
                return name.endsWith(pattern.toLowerCase());
            }
            if (pattern.endsWith('/*')) {
                return mime.startsWith(pattern.slice(0, -1));
            }
            return mime === pattern;
        });

        return ok ? null : this.t('errors.bad_type');
    }

    startAll() {
        this.items
            .filter((i) => i.status === STATUS.QUEUED || i.status === STATUS.FAILED)
            .forEach((i) => {
                i.status = STATUS.QUEUED;
            });

        this.pump();
    }

    /** 依 concurrency 補滿正在跑的上傳 */
    pump() {
        while (this.active < this.settings.concurrency) {
            const next = this.items.find((i) => i.status === STATUS.QUEUED);

            if (!next) {
                break;
            }

            this.upload(next);
        }

        this.sync();
    }

    async upload(item) {
        item.status = STATUS.UPLOADING;
        item.error = null;
        this.active += 1;
        this.paint(item);

        item.uploader = new ChunkUploader(item, this.settings, {
            progress: (target, ratio) => {
                target.progress = ratio;
                this.paint(target);
                this.emit('progress', { item: target, ratio });
            },
            notice: (target, code) => {
                this.emit('notice', { item: target, code });
            },
        });

        try {
            item.status = STATUS.UPLOADING;

            const result = await item.uploader.run();

            item.status = STATUS.DONE;
            item.progress = 1;
            item.serverId = result.id;
            item.url = result.url;

            this.emit('complete', { item, result });
        } catch (error) {
            if (error.name === 'AbortError') {
                item.status = STATUS.CANCELLED;
                item.error = this.t('errors.aborted');
            } else {
                item.attempts += 1;

                const canRetry = item.attempts <= (this.settings.retry?.times ?? 0);

                item.status = STATUS.FAILED;
                item.error = error.status
                    ? this.t('errors.server', { status: error.status })
                    : this.t('errors.network');

                this.emit('failed', { item, error, willRetry: canRetry });

                if (canRetry) {
                    // 指數退避：連續失敗時不要一直猛敲
                    const wait = (this.settings.retry.backoff || 600) * item.attempts;

                    setTimeout(() => {
                        if (item.status === STATUS.FAILED) {
                            item.status = STATUS.QUEUED;
                            this.pump();
                        }
                    }, wait);
                }
            }
        } finally {
            this.active -= 1;
            item.uploader = null;
            this.paint(item);
            this.sync();
            this.pump();

            if (this.items.every((i) => i.status !== STATUS.UPLOADING && i.status !== STATUS.QUEUED)) {
                this.emit('allDone', { items: this.items });
            }
        }
    }

    /**
     * 項目上的操作。
     *
     * cancel 與 remove 都會發請求（abort / remove 端點），連點兩下就是兩個請求 ——
     * 第二個多半會拿到 403（票已撤銷）或 404（檔案已刪），在 console 留下
     * 看起來很嚴重但其實無害的錯誤。retry 連點則會把同一個項目重複排進佇列。
     *
     * 所以整組操作用 item.locked 上鎖，並且把按鈕真的 disabled ——
     * 只靠旗標的話使用者還是看得到可按的按鈕，體感上像沒反應。
     */
    async handleAction(action, item) {
        if (item.locked) {
            return;
        }

        item.locked = true;
        this.lockActions(item, true);

        try {
            if (action === 'cancel') {
                // abort() 會等伺服器清掉暫存檔，這段期間不能再按
                await item.uploader?.abort();
                item.status = STATUS.CANCELLED;
                this.paint(item);
                this.sync();
                return;
            }

            if (action === 'retry') {
                item.attempts = 0;
                item.status = STATUS.QUEUED;
                this.paint(item);
                this.pump();
                return;
            }

            if (action === 'remove') {
                await this.remove(item);
            }
        } finally {
            item.locked = false;

            // remove 成功的話節點已經不在了，lockActions 會自己跳過
            this.lockActions(item, false);
        }
    }

    /** 把某個項目的操作鈕全部停用 / 恢復 */
    lockActions(item, locked) {
        const node = this.root.querySelector('[data-item="' + item.id + '"]');

        if (!node) {
            return;
        }

        node.classList.toggle('is-locked', locked);

        node.querySelectorAll('[data-action]').forEach((button) => {
            button.disabled = locked;
        });
    }

    async remove(item) {
        item.uploader?.abort();

        /*
         * 既有項目沒有 File 記錄（id 為 null）—— 例如使用者頭像存在
         * users.avatar 欄位，沒有可刪的資料列。這種只做本地移除，
         * 並在表單裡放一個旗標，讓 controller 自己決定怎麼刪。
         */
        if (item.existing && !item.serverId) {
            this.removedExisting = true;
        }

        // 已經在伺服器列管的要真的刪掉
        if (item.serverId) {
            const body = new FormData();
            body.append('id', String(item.serverId));

            const token = document.querySelector('meta[name="csrf-token"]');

            try {
                await fetch(this.settings.endpoints.remove, {
                    method: 'POST',
                    body,
                    credentials: 'same-origin',
                    headers: {
                        'X-CSRF-TOKEN': token ? token.getAttribute('content') : '',
                        'X-Requested-With': 'XMLHttpRequest',
                        Accept: 'application/json',
                    },
                });
            } catch (e) {
                console.error('FileDrop：刪除失敗', e);
            }
        }

        if (item.file) {
            preview.release(item.file);
        }

        this.items = this.items.filter((i) => i !== item);
        this.root.querySelector('[data-item="' + item.id + '"]')?.remove();

        // 騰出空位了，「已達上限」的提示不該繼續掛著
        if (this.items.length < this.settings.maxFiles) {
            this.notice(null);
        }

        this.emit('removed', { item });
        this.sync();
    }

    /* ------------------------------------------------------------ */
    /* 畫面                                                          */
    /* ------------------------------------------------------------ */

    loadExisting() {
        (this.settings.existing || []).forEach((file) => {
            const item = {
                id: 'fdi-' + (sequence += 1),
                file: null,
                name: file.name,
                displayName: file.name,
                size: file.size,
                mime: file.mime,
                url: file.url,
                status: STATUS.DONE,
                progress: 1,
                serverId: file.id,
                // 標記來源，移除時要走本地路徑而不是打 remove 端點
                existing: true,
                locked: false,
            };

            this.items.push(item);
            this.renderItem(item);
        });
    }

    itemMarkup() {
        if (this.template) {
            return this.template.innerHTML;
        }

        return `
<div class="cg-filedrop-item" data-item role="listitem">
    <div class="cg-filedrop-media" data-slot="preview"></div>
    <div class="cg-filedrop-info">
        <input class="cg-filedrop-name" data-rename type="text" aria-label="">
        <p class="cg-filedrop-meta"><span data-slot="size"></span> · <span data-slot="status"></span></p>
        <p class="cg-filedrop-error" data-slot="error"></p>
        <div class="cg-filedrop-bar"><span data-slot="bar"></span></div>
    </div>
    <div class="cg-filedrop-actions">
        <button type="button" data-action="cancel" data-slot="cancel"></button>
        <button type="button" data-action="retry" data-slot="retry"></button>
        <button type="button" data-action="remove" data-slot="remove"></button>
    </div>
</div>`;
    }

    async renderItem(item) {
        const wrapper = document.createElement('div');
        wrapper.innerHTML = this.itemMarkup().trim();

        const node = wrapper.firstElementChild;
        node.dataset.item = item.id;

        const name = node.querySelector('[data-rename]');

        if (name) {
            // 完整檔名放 title，截斷後滑鼠移上去仍看得到
            name.title = item.displayName;

            if (this.settings.rename === false) {
                // 不可改名就換成純文字，避免出現一個看起來能點但沒作用的輸入框
                const text = document.createElement('span');
                text.className = name.className;
                text.textContent = item.displayName;
                text.title = item.displayName;
                name.replaceWith(text);
            } else {
                name.value = item.displayName;
                name.setAttribute('aria-label', this.t('rename_hint'));
                this.fitInput(name);
                name.addEventListener('input', () => this.fitInput(name));
            }
        }

        node.querySelector('[data-slot="cancel"]')?.replaceChildren(this.t('cancel'));
        node.querySelector('[data-slot="retry"]')?.replaceChildren(this.t('retry'));
        node.querySelector('[data-slot="remove"]')?.replaceChildren(this.t('remove'));

        this.list.appendChild(node);

        this.paint(item);

        // 預覽是非同步的，先把項目放上去再補圖
        if (item.file) {
            const media = await preview.build(item.file, this.settings);

            if (media) {
                node.querySelector('[data-slot="preview"]')?.replaceChildren(media);
            }
        } else if (item.url && (item.mime || '').startsWith('image/')) {
            const img = document.createElement('img');
            img.className = 'cg-filedrop-thumb';
            img.src = item.url;
            img.alt = '';
            node.querySelector('[data-slot="preview"]')?.replaceChildren(img);
        }
    }

    /**
     * tag 版型的檔名輸入框依內容縮放。
     *
     * 用 size 屬性而不是 CSS width：input 沒有 intrinsic sizing，
     * 給固定寬度的話短檔名留一堆空白、長檔名又被硬切。
     * 上限 24ch 是為了「不會撐爆容器」—— 超過就靠 CSS 截斷。
     */
    fitInput(input) {
        if (this.settings.layout !== 'tag') {
            return;
        }

        const length = (input.value || '').length;

        input.size = Math.min(24, Math.max(6, length));
    }

    paint(item) {
        const node = this.root.querySelector('[data-item="' + item.id + '"]');

        if (!node) {
            return;
        }

        node.dataset.status = item.status;

        node.querySelector('[data-slot="size"]')?.replaceChildren(bytes(item.size));
        node.querySelector('[data-slot="status"]')?.replaceChildren(this.t('status.' + item.status));

        const error = node.querySelector('[data-slot="error"]');
        if (error) {
            error.textContent = item.error || '';
            error.hidden = !item.error;
        }

        const bar = node.querySelector('[data-slot="bar"]');
        if (bar) {
            bar.style.width = Math.round((item.progress || 0) * 100) + '%';
        }

        const show = (slot, visible) => {
            const button = node.querySelector('[data-slot="' + slot + '"]');
            if (button) {
                button.hidden = !visible;
                // 操作進行中就維持停用，否則 paint() 會把鎖解掉
                button.disabled = !!item.locked;
            }
        };

        show('cancel', item.status === STATUS.UPLOADING || item.status === STATUS.FINALIZING);
        show('retry', item.status === STATUS.FAILED || item.status === STATUS.CANCELLED);
        show('remove', item.status !== STATUS.UPLOADING);
    }

    /** 更新統計、送出用的 hidden input、開始鈕 */
    sync() {
        const done = this.items.filter((i) => i.status === STATUS.DONE);

        if (this.empty) {
            this.empty.hidden = this.items.length > 0;
        }

        if (this.queueLabel) {
            this.queueLabel.textContent = this.items.length
                ? this.t('queue', { done: done.length, total: this.items.length })
                : '';
        }

        // dropzone='auto'：佇列滿了就收起，移除檔案後再出現
        if (this.zone && this.settings.dropzone === 'auto') {
            this.zone.hidden = this.items.length >= this.settings.maxFiles;
        }

        /*
         * 備援選檔鈕：只在拖放區看不到時出現。
         * 兩者同時顯示是多餘的，但少了它就會出現「拖放區收起後無法再選檔」
         * 的死路 —— 尤其單檔模式，第一個檔案進來後 zone 就收了。
         */
        const fallback = this.root.querySelector('[data-filedrop-browse-fallback]');

        if (fallback) {
            const zoneVisible = this.zone && !this.zone.hidden;
            const full = this.items.length >= this.settings.maxFiles;

            // 滿了也不顯示：單檔模式要換檔請先移除，語意比較清楚
            fallback.hidden = Boolean(zoneVisible) || full;
        }

        if (this.startButton) {
            this.startButton.hidden = !this.items.some(
                (i) => i.status === STATUS.QUEUED || i.status === STATUS.FAILED
            );
            this.startButton.textContent = this.t('upload_all', {
                count: this.items.filter((i) => i.status === STATUS.QUEUED).length,
            });
        }

        // 完成的檔案 id 才會隨表單送出
        if (this.inputs) {
            const hidden = done
                // 沒有 serverId 的既有項目（例如頭像）不需要回送 id
                .filter((item) => item.serverId)
                .map((item) => {
                    const input = document.createElement('input');
                    input.type = 'hidden';
                    input.name = this.settings.multiple
                        ? this.settings.name + '[]'
                        : this.settings.name;
                    input.value = String(item.serverId);
                    return input;
                });

            // 既有項目被移除時送出旗標，讓 controller 知道要刪
            if (this.removedExisting && this.settings.removedField) {
                const flag = document.createElement('input');
                flag.type = 'hidden';
                flag.name = this.settings.removedField;
                flag.value = '1';
                hidden.push(flag);
            }

            this.inputs.replaceChildren(...hidden);
        }

        this.root.dataset.blocking = String(this.blockingItems().length);
    }
}

export default FileDrop;
