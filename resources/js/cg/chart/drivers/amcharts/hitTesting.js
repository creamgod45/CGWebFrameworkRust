/**
 * amCharts 命中判斷的 canvas 雜訊容錯。
 *
 * amCharts 用一張看不見的「ghost」canvas 判斷滑鼠點到哪個物件：每個可互動物件
 * 畫成獨一無二的顏色，點擊時讀回該像素的顏色，再「完全相等」比對查表。
 * 有些瀏覽器（防指紋保護、隱私外掛）會在 getImageData 讀回時加入 ±1～2 的雜訊，
 * 顏色一差就查不到，結果是按鈕、滑桿、圖例等原生 UI 全部（或隨機）點不到，
 * 而拖曳縮放與游標因為不靠這張表，看起來仍然正常。
 *
 * amCharts 的顏色 id 是把序號的位元交錯分配到 R/G/B 高位（distributeId），
 * 相鄰 id 在每個色版至少相差 16 階（4096 個物件以內），遠大於雜訊，
 * 所以「完全相等查不到時，改找誤差在容許範圍內最接近的顏色」是安全的。
 *
 * 只在偵測到讀取雜訊時才套用；正常瀏覽器完全不改 amCharts 的行為。
 */

/** 每個色版容許的最大誤差。雜訊實測為 ±1～2；相鄰 id 至少差 16。 */
export const NOISE_TOLERANCE = 3;

/** "rgba(0, 128, 0, 1)" → [0, 128, 0]；amCharts _colorMap 的 key 格式。 */
export function parseColorKey(key) {
    const match = /(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/.exec(String(key));

    return match ? [Number(match[1]), Number(match[2]), Number(match[3])] : null;
}

/**
 * 在已登記的顏色裡找最接近 rgb 的一個；每個色版誤差都在 tolerance 內才算數。
 * 純黑（背景，什麼都沒畫）一律不算命中。
 */
export function nearestColorKey(rgb, keys, tolerance = NOISE_TOLERANCE) {
    if (!rgb || (rgb[0] <= tolerance && rgb[1] <= tolerance && rgb[2] <= tolerance)) return null;

    let best = null;
    let bestDistance = Infinity;

    for (const key of keys) {
        const color = parseColorKey(key);

        if (!color) continue;

        const dr = Math.abs(color[0] - rgb[0]);
        const dg = Math.abs(color[1] - rgb[1]);
        const db = Math.abs(color[2] - rgb[2]);

        if (dr > tolerance || dg > tolerance || db > tolerance) continue;

        const distance = dr + dg + db;

        if (distance < bestDistance) {
            best = key;
            bestDistance = distance;
        }
    }

    return best;
}

let noisy = null;

/**
 * 瀏覽器是否會在 canvas 讀回時加入雜訊（結果快取）。
 * 畫幾塊已知顏色再讀回，任何一個像素不相等就算有雜訊。
 */
export function canvasReadbackIsNoisy(doc = typeof document === 'undefined' ? null : document) {
    if (noisy !== null) return noisy;
    if (!doc) return (noisy = false);

    try {
        const canvas = doc.createElement('canvas');
        const size = 16;
        const colors = [[12, 34, 56], [128, 0, 128], [0, 192, 64], [200, 200, 16]];

        canvas.width = size * colors.length;
        canvas.height = size;

        const context = canvas.getContext('2d', { willReadFrequently: true });

        colors.forEach(([r, g, b], index) => {
            context.fillStyle = `rgb(${r},${g},${b})`;
            context.fillRect(index * size, 0, size, size);
        });

        const data = context.getImageData(0, 0, canvas.width, size).data;

        noisy = false;

        for (let index = 0; index < data.length; index += 4) {
            const [r, g, b] = colors[Math.floor((index / 4) % canvas.width / size)];

            if (data[index] !== r || data[index + 1] !== g || data[index + 2] !== b) {
                noisy = true;
                break;
            }
        }
    } catch {
        noisy = false;
    }

    return noisy;
}

/** 測試用：重設偵測快取。 */
export function resetNoiseDetection(value = null) {
    noisy = value;
}

/**
 * 讓單一 amCharts renderer 的命中查詢容忍讀取雜訊。只包一層：先用 amCharts 原本的
 * 完全比對，查不到時才找最接近的顏色。不支援的 amCharts 版本（找不到內部方法）不做任何事。
 *
 * @returns {boolean} 是否已套用
 */
export function tolerateCanvasNoise(renderer, { force = false } = {}) {
    if (!renderer || renderer.__cgNoiseTolerant) return Boolean(renderer && renderer.__cgNoiseTolerant);

    const ghost = renderer._ghostLayer;
    const supported = typeof renderer._getHitTarget === 'function'
        && typeof renderer.getObjectAtPoint === 'function'
        && renderer._colorMap && typeof renderer._colorMap === 'object'
        && ghost && typeof ghost.getImageData === 'function' && typeof ghost.getImageArray === 'function';

    if (!supported || (!force && !canvasReadbackIsNoisy())) return false;

    const lookup = (data) => {
        const key = nearestColorKey([data[0], data[1], data[2]], Object.keys(renderer._colorMap));

        return key ? renderer._colorMap[key] : undefined;
    };

    const exactHitTarget = renderer._getHitTarget.bind(renderer);
    const exactObjectAtPoint = renderer.getObjectAtPoint.bind(renderer);

    renderer._getHitTarget = (point, bbox, target) => {
        const hit = exactHitTarget(point, bbox, target);

        if (hit) return hit;

        // 與 amCharts 相同的前置條件：點在範圍內、事件目標在圖表的 canvas 圖層裡
        if (!bbox || bbox.width === 0 || bbox.height === 0
            || point.x < bbox.left || point.x > bbox.right || point.y < bbox.top || point.y > bbox.bottom) return hit;
        if (!target || !renderer._layerDom || !renderer._layerDom.contains(target)) return hit;

        return lookup(ghost.getImageData(point, bbox).data) ?? hit;
    };

    renderer.getObjectAtPoint = (point) => exactObjectAtPoint(point) ?? lookup(ghost.getImageArray(point));
    renderer.__cgNoiseTolerant = true;

    return true;
}
