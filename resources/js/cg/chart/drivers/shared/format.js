/**
 * 中立格式語法，所有驅動共用。
 *
 * 數字：Excel／ICU 風格的小數樣式，例如 "#,###.##"、"0.0"、"#.#%"、"$#,###"
 *   - 小數位數 = "." 之後的 0／# 個數（0 補零、# 可省略）
 *   - 含 "," 代表千分位
 *   - 以 "%" 結尾代表乘以 100 後加上百分號
 *   - 其他字元（例如 "$"）原樣當前綴／後綴
 *
 * tooltip：{name} {category} {date} {value}（驅動自行轉成原生佔位語法）
 */

export function formatNumber(pattern, input) {
    const value = Number(input);

    if (!Number.isFinite(value)) return '';

    const match = /^([^#0,.%]*)([#0,]*)(?:\.([#0]*))?(%?)(.*)$/.exec(String(pattern || '#,###.##'));
    const [, prefix, integer, decimals = '', percent, suffix] = match;
    const scaled = percent ? value * 100 : value;
    const min = (decimals.match(/0/g) || []).length;

    return prefix + new Intl.NumberFormat('en-US', {
        useGrouping: integer.includes(','),
        minimumFractionDigits: min,
        maximumFractionDigits: decimals.length,
    }).format(scaled) + percent + suffix;
}

export function renderTooltip(template, values) {
    return String(template).replace(/\{(name|category|date|value)\}/g, (_, key) => (values[key] ?? ''));
}
