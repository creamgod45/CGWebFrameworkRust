export function parseIsoDate(value) {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(value || ''));
    if (!match) return null;

    const year = Number(match[1]);
    const month = Number(match[2]);
    const day = Number(match[3]);
    const date = new Date(Date.UTC(year, month - 1, day));

    if (date.getUTCFullYear() !== year || date.getUTCMonth() !== month - 1 || date.getUTCDate() !== day) {
        return null;
    }

    return { year, month, day };
}

export function isoDate(year, month, day) {
    return [year, String(month).padStart(2, '0'), String(day).padStart(2, '0')].join('-');
}

export function addDateDays(value, amount) {
    const parsed = parseIsoDate(value);
    if (!parsed) return null;
    const date = new Date(Date.UTC(parsed.year, parsed.month - 1, parsed.day + amount));
    return isoDate(date.getUTCFullYear(), date.getUTCMonth() + 1, date.getUTCDate());
}

export function addDateMonths(value, amount) {
    const parsed = parseIsoDate(value);
    if (!parsed) return null;
    const target = new Date(Date.UTC(parsed.year, parsed.month - 1 + amount, 1));
    const lastDay = new Date(Date.UTC(target.getUTCFullYear(), target.getUTCMonth() + 1, 0)).getUTCDate();
    return isoDate(target.getUTCFullYear(), target.getUTCMonth() + 1, Math.min(parsed.day, lastDay));
}

export function calendarDates(year, month, weekStartsOn = 1) {
    const first = new Date(Date.UTC(year, month - 1, 1));
    const offset = (first.getUTCDay() - weekStartsOn + 7) % 7;
    const start = new Date(Date.UTC(year, month - 1, 1 - offset));

    return Array.from({ length: 42 }, (_, index) => {
        const date = new Date(start.getTime());
        date.setUTCDate(start.getUTCDate() + index);

        return isoDate(date.getUTCFullYear(), date.getUTCMonth() + 1, date.getUTCDate());
    });
}

export function formatIsoDate(value, format = 'Y-m-d') {
    const parsed = parseIsoDate(value);
    if (!parsed) return '';
    const values = { Y: String(parsed.year), m: String(parsed.month).padStart(2, '0'), d: String(parsed.day).padStart(2, '0') };

    return format.replace(/[Ymd]/g, (token) => values[token]);
}
