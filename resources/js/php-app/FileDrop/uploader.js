/**
 * 分塊上傳的傳輸層。
 *
 * 設計重點：
 *   - File.slice() 只是建立一個「視窗」，不會把資料讀進記憶體。
 *     真正被讀取的是 fetch 送出時，而且一次只有一個分塊。
 *   - offset 由伺服器回傳為準，不由前端累加。這樣網路重試、
 *     伺服器端寫入失敗、409 位置不同步都能自動續傳而不是整份重來。
 *   - AbortController 讓「中斷」是真的中斷連線，不是等它跑完再丟掉。
 */

const json = (response) => response.json().catch(() => ({}));

export class ChunkUploader {
    constructor(item, settings, hooks = {}) {
        this.item = item;
        this.settings = settings;
        this.hooks = hooks;
        this.controller = null;
        this.aborted = false;
    }

    headers() {
        const token = document.querySelector('meta[name="csrf-token"]');

        return {
            'X-CSRF-TOKEN': token ? token.getAttribute('content') : '',
            'X-Requested-With': 'XMLHttpRequest',
            Accept: 'application/json',
        };
    }

    post(url, body, signal) {
        return fetch(url, {
            method: 'POST',
            body: body,
            credentials: 'same-origin',
            headers: this.headers(),
            signal: signal,
        });
    }

    /** 開一次上傳，取得 uploadId 與票 */
    async init() {
        const body = new FormData();
        body.append('name', this.item.file.name);
        body.append('size', String(this.item.file.size));
        body.append('mime', this.item.file.type || 'application/octet-stream');

        const response = await this.post(this.settings.endpoints.init, body);

        if (!response.ok) {
            throw await this.error(response);
        }

        const payload = await json(response);

        this.item.uploadId = payload.uploadId;
        this.item.token = payload.token;
        this.item.offset = payload.offset || 0;

        return payload;
    }

    /**
     * 主迴圈：一塊一塊送，直到 offset 追上檔案大小。
     * 每一塊之前可選擇先問伺服器忙不忙。
     */
    async run() {
        if (!this.item.uploadId) {
            await this.init();
        }

        const { file } = this.item;
        const size = this.settings.chunkSize;

        while (this.item.offset < file.size) {
            if (this.aborted) {
                throw this.abortError();
            }

            if (this.settings.probe) {
                await this.waitForServer();
            }

            const end = Math.min(this.item.offset + size, file.size);
            // slice 不複製資料，只是描述範圍
            const blob = file.slice(this.item.offset, end);

            const sent = await this.sendChunk(blob, this.item.offset);

            // 一律以伺服器回報的位置為準
            this.item.offset = sent.offset;

            // 分塊回應順便帶了忙碌狀態，下一輪就不必再問一次 status
            this.lastBusy = sent.busy ?? null;

            this.hooks.progress?.(this.item, this.item.offset / file.size);
        }

        return this.complete();
    }

    async sendChunk(blob, offset) {
        const body = new FormData();
        body.append('uploadId', this.item.uploadId);
        body.append('token', this.item.token);
        body.append('offset', String(offset));
        body.append('chunk', blob, 'chunk');

        this.controller = new AbortController();

        const response = await this.post(
            this.settings.endpoints.chunk,
            body,
            this.controller.signal
        );

        // 409：位置對不上。伺服器會告訴我們實際位置，從那裡續傳
        if (response.status === 409) {
            const payload = await json(response);

            this.hooks.notice?.(this.item, 'offset');

            return { offset: payload.offset || 0 };
        }

        if (!response.ok) {
            throw await this.error(response);
        }

        return json(response);
    }

    async complete() {
        const body = new FormData();
        body.append('uploadId', this.item.uploadId);
        body.append('token', this.item.token);
        body.append('displayName', this.item.displayName || this.item.file.name);

        const response = await this.post(this.settings.endpoints.complete, body);

        if (!response.ok) {
            throw await this.error(response);
        }

        return json(response);
    }

    /**
     * 伺服器忙碌時退讓。
     *
     * 兩個訊號：
     *   1. busy 旗標 —— 伺服器自己回報 in-flight 分塊數已達上限
     *   2. RTT —— 「能多快回應」本身就是健康指標。worker 全滿時
     *      這個請求會排隊，往返時間自然拉長，不需要查任何系統指標。
     *
     * 上一塊的回應已經帶了 busy，就不必再多打一次 status。
     */
    async waitForServer() {
        if (this.lastBusy === false) {
            // 上一塊回報不忙，直接繼續
            return;
        }

        const started = performance.now();

        try {
            const response = await fetch(this.settings.endpoints.status, {
                credentials: 'same-origin',
                headers: { Accept: 'application/json' },
            });

            if (!response.ok) {
                return;
            }

            const payload = await json(response);
            const rtt = performance.now() - started;

            // 回應慢也視為吃緊，即使伺服器說不忙
            const slow = rtt > (this.settings.slowThreshold || 1200);

            if (payload.busy || slow) {
                this.hooks.notice?.(this.item, 'busy');
                await new Promise((r) => setTimeout(r, payload.retryAfter || 1500));
            }
        } catch (e) {
            // 探測失敗不該讓上傳中止，照原速度繼續
        }
    }

    /** 真正切斷連線並請伺服器清掉暫存檔 */
    async abort() {
        // 已經中斷過就不要再打一次 abort 端點：票已撤銷，第二次會拿到
        // 看起來很嚴重但無害的 403
        if (this.aborted) {
            return;
        }

        this.aborted = true;
        this.controller?.abort();

        if (!this.item.uploadId) {
            return;
        }

        const body = new FormData();
        body.append('uploadId', this.item.uploadId);
        body.append('token', this.item.token);

        try {
            await this.post(this.settings.endpoints.abort, body);
        } catch (e) {
            // 中斷時的清理失敗不影響前端狀態，伺服器有 TTL 會過期
        }
    }

    abortError() {
        const error = new Error('aborted');
        error.name = 'AbortError';
        return error;
    }

    async error(response) {
        const payload = await json(response);
        const error = new Error(payload.message || ('HTTP ' + response.status));

        error.status = response.status;
        error.payload = payload;

        return error;
    }
}

export default ChunkUploader;
