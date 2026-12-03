/**
 * 預覽與縮圖。
 *
 * 縮圖用 canvas 在前端切，不上傳原圖再請伺服器處理 ——
 * 使用者選完檔案就看得到，而且不佔伺服器資源。
 *
 * ObjectURL 用完一定要 revoke，不然選幾十張圖記憶體就回不來了。
 */

const urls = new WeakMap();

/** 建立 object URL 並記住，之後統一釋放 */
function objectUrl(file) {
    const url = URL.createObjectURL(file);

    if (!urls.has(file)) {
        urls.set(file, []);
    }

    urls.get(file).push(url);

    return url;
}

export function release(file) {
    (urls.get(file) || []).forEach((url) => URL.revokeObjectURL(url));
    urls.delete(file);
}

export const kind = (file) => {
    const mime = file.type || '';

    if (mime.startsWith('image/')) return 'image';
    if (mime.startsWith('video/')) return 'video';
    if (mime.startsWith('audio/')) return 'audio';

    return 'file';
};

/**
 * 圖片縮圖：載進 Image 再畫到 canvas。
 * fit=cover 裁切填滿、contain 完整置中。
 */
export function imageThumbnail(file, { width, height, fit }) {
    return new Promise((resolve, reject) => {
        const image = new Image();
        const url = objectUrl(file);

        image.onload = () => {
            const canvas = document.createElement('canvas');
            canvas.width = width;
            canvas.height = height;

            const context = canvas.getContext('2d');
            const scale = fit === 'contain'
                ? Math.min(width / image.width, height / image.height)
                : Math.max(width / image.width, height / image.height);

            const w = image.width * scale;
            const h = image.height * scale;

            context.drawImage(image, (width - w) / 2, (height - h) / 2, w, h);

            resolve(canvas.toDataURL('image/jpeg', 0.82));
        };

        image.onerror = () => reject(new Error('cannot decode image'));
        image.src = url;
    });
}

/**
 * 影片縮圖：跳到第 0.1 秒抓一幀。
 * 不從第 0 秒抓 —— 很多影片開頭是黑畫面。
 */
export function videoThumbnail(file, { width, height }) {
    return new Promise((resolve, reject) => {
        const video = document.createElement('video');

        video.preload = 'metadata';
        video.muted = true;
        video.playsInline = true;

        video.onloadeddata = () => {
            video.currentTime = Math.min(0.1, video.duration || 0.1);
        };

        video.onseeked = () => {
            const canvas = document.createElement('canvas');
            canvas.width = width;
            canvas.height = height;

            const scale = Math.max(width / video.videoWidth, height / video.videoHeight);
            const w = video.videoWidth * scale;
            const h = video.videoHeight * scale;

            canvas.getContext('2d').drawImage(video, (width - w) / 2, (height - h) / 2, w, h);

            resolve(canvas.toDataURL('image/jpeg', 0.82));
        };

        video.onerror = () => reject(new Error('cannot decode video'));
        video.src = objectUrl(file);
    });
}

/**
 * 產生預覽節點。回傳 null 代表這個型別不預覽，
 * 呼叫端自己決定要顯示什麼（通常是副檔名圖示）。
 */
export async function build(file, settings) {
    const type = kind(file);
    const allow = settings.preview || {};

    if (type === 'image' && allow.image) {
        const img = document.createElement('img');
        img.className = 'cg-filedrop-thumb';
        img.alt = '';

        try {
            img.src = await imageThumbnail(file, settings.thumbnail);
        } catch (e) {
            return null;
        }

        return img;
    }

    if (type === 'video' && allow.video) {
        const wrap = document.createElement('div');
        wrap.className = 'cg-filedrop-thumb cg-filedrop-thumb--video';

        try {
            const img = document.createElement('img');
            img.src = await videoThumbnail(file, settings.thumbnail);
            img.alt = '';
            wrap.appendChild(img);
        } catch (e) {
            // 抓不到幀就退回純播放器
        }

        const video = document.createElement('video');
        video.controls = true;
        video.preload = 'metadata';
        video.src = objectUrl(file);
        wrap.appendChild(video);

        return wrap;
    }

    if (type === 'audio' && allow.audio) {
        const audio = document.createElement('audio');
        audio.className = 'cg-filedrop-audio';
        audio.controls = true;
        audio.preload = 'metadata';
        audio.src = objectUrl(file);

        return audio;
    }

    return null;
}

export default { build, release, kind };
