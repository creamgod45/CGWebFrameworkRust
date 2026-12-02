/**
 * 端點設定的唯一讀取入口（renderBlade / renderToken / linker 共用）。
 *
 * Blade 在 <html data-cg-endpoints="..."> 給出網站專屬的 meta 名稱，
 * 該 meta 的內容是 JSON：{ r: render, t: render token, l: linker }。
 * （網址隱蔽只是降低盲掃命中率，授權仍由伺服器端負責。）
 *
 * 設定缺失或格式錯誤一律丟出明確錯誤，不回退到舊的固定網址。
 */

const FIELDS = { render: 'r', renderToken: 't', linker: 'l' };

let cached = null;

function load() {
    const name = document.documentElement?.getAttribute?.('data-cg-endpoints');

    if (!name) {
        throw new Error('端點設定缺失：<html> 沒有 data-cg-endpoints。');
    }

    const el = document.querySelector('meta[name="' + name + '"]');
    const raw = el ? el.getAttribute('content') : null;

    if (!raw) {
        throw new Error('端點設定缺失：找不到 meta「' + name + '」。');
    }

    let parsed;

    try {
        parsed = JSON.parse(raw);
    } catch (error) {
        throw new Error('端點設定格式錯誤：meta「' + name + '」不是合法 JSON。');
    }

    if (!parsed || typeof parsed !== 'object') {
        throw new Error('端點設定格式錯誤：meta「' + name + '」不是物件。');
    }

    return parsed;
}

/** @param {'render'|'renderToken'|'linker'} key */
export function endpoint(key) {
    const code = FIELDS[key];

    if (!code) {
        throw new Error('未知的端點：' + key);
    }

    cached ??= load();

    const url = cached[code];

    if (typeof url !== 'string' || url === '') {
        throw new Error('端點設定格式錯誤：缺少「' + key + '」(' + code + ')。');
    }

    return url;
}

/** 測試用：清掉快取 */
export function resetEndpoints() {
    cached = null;
}
