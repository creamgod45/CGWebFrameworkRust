import { addDateDays, addDateMonths, calendarDates, formatIsoDate, parseIsoDate } from './dateMath.js';

const wired = new WeakMap();
const bindings = new Set();

function sweep() {
    bindings.forEach((entry) => {
        if (entry.element.isConnected) return;
        entry.off();
        wired.delete(entry.element);
        bindings.delete(entry);
    });
}

function wire(element) {
    if (wired.has(element)) return;

    const input = element.querySelector(':scope [data-date-picker-value]');
    const trigger = element.querySelector(':scope [data-date-picker-trigger]');
    const display = trigger?.querySelector('[data-date-picker-display]');
    const calendar = element.querySelector(':scope [data-date-picker-calendar]');
    const grid = calendar?.querySelector('[data-date-picker-grid]');
    const monthLabel = calendar?.querySelector('[data-date-picker-month-label]');
    const previous = calendar?.querySelector('[data-date-picker-previous]');
    const next = calendar?.querySelector('[data-date-picker-next]');
    const label = element.querySelector(':scope > .cg-field__label');

    if (!input || !trigger || !display || !calendar || !grid || !monthLabel) return;

    const format = element.dataset.datePickerFormat || 'Y-m-d';
    const weekStart = Number(element.dataset.datePickerWeekStart) === 0 ? 0 : 1;
    const placeholder = element.dataset.datePickerPlaceholder || '選擇日期';
    const locale = document.documentElement.lang || navigator.language || 'zh-TW';
    const today = new Date();
    const todayValue = [today.getFullYear(), String(today.getMonth() + 1).padStart(2, '0'), String(today.getDate()).padStart(2, '0')].join('-');
    let month = element.dataset.datePickerMonth;
    let opened = false;

    const inRange = (value) => (!input.min || value >= input.min) && (!input.max || value <= input.max);

    const paintValue = () => {
        display.textContent = input.value ? formatIsoDate(input.value, format) : placeholder;
        trigger.classList.toggle('is-placeholder', !input.value);
    };

    const renderMonth = () => {
        const parsed = parseIsoDate(month + '-01') || parseIsoDate(todayValue);
        month = `${parsed.year}-${String(parsed.month).padStart(2, '0')}`;
        const first = new Date(Date.UTC(parsed.year, parsed.month - 1, 1));
        monthLabel.textContent = new Intl.DateTimeFormat(locale, { year: 'numeric', month: 'long', timeZone: 'UTC' }).format(first);
        grid.replaceChildren();

        const header = document.createElement('div');
        header.className = 'cg-date-picker__week';
        header.setAttribute('role', 'row');
        const sunday = new Date(Date.UTC(2024, 0, 7));
        for (let offset = 0; offset < 7; offset++) {
            const day = new Date(sunday.getTime());
            day.setUTCDate(sunday.getUTCDate() + ((weekStart + offset) % 7));
            const cell = document.createElement('span');
            cell.className = 'cg-date-picker__weekday';
            cell.setAttribute('role', 'columnheader');
            cell.textContent = new Intl.DateTimeFormat(locale, { weekday: 'narrow', timeZone: 'UTC' }).format(day);
            header.append(cell);
        }
        grid.append(header);

        const dates = calendarDates(parsed.year, parsed.month, weekStart);
        for (let week = 0; week < 6; week++) {
            const row = document.createElement('div');
            row.className = 'cg-date-picker__week';
            row.setAttribute('role', 'row');

            dates.slice(week * 7, week * 7 + 7).forEach((value) => {
                const date = parseIsoDate(value);
                const button = document.createElement('button');
                button.type = 'button';
                button.className = 'cg-date-picker__day';
                button.dataset.datePickerDay = value;
                button.setAttribute('role', 'gridcell');
                button.setAttribute('aria-selected', input.value === value ? 'true' : 'false');
                button.textContent = String(date.day);
                button.disabled = !inRange(value);
                button.tabIndex = input.value === value || (!input.value && value === todayValue) ? 0 : -1;
                button.classList.toggle('is-outside', date.month !== parsed.month);
                button.classList.toggle('is-selected', input.value === value);
                if (value === todayValue) button.setAttribute('aria-current', 'date');
                row.append(button);
            });
            grid.append(row);
        }

        const monthStart = `${month}-01`;
        const previousMonthEnd = addDateDays(monthStart, -1);
        const nextMonthStart = addDateMonths(monthStart, 1);
        if (previous) previous.disabled = Boolean(input.min && previousMonthEnd < input.min);
        if (next) next.disabled = Boolean(input.max && nextMonthStart > input.max);
    };

    const close = (restoreFocus = false) => {
        opened = false;
        calendar.hidden = true;
        trigger.setAttribute('aria-expanded', 'false');
        if (restoreFocus) trigger.focus({ preventScroll: true });
    };

    const focusDate = (value) => {
        if (!value || !inRange(value)) return;
        month = value.slice(0, 7);
        renderMonth();
        requestAnimationFrame(() => grid.querySelector(`[data-date-picker-day="${value}"]`)?.focus());
    };

    const open = () => {
        if (trigger.disabled) return;
        opened = true;
        calendar.hidden = false;
        trigger.setAttribute('aria-expanded', 'true');
        const focusValue = input.value && inRange(input.value)
            ? input.value
            : inRange(todayValue)
                ? todayValue
                : input.min && todayValue < input.min
                    ? input.min
                    : input.max && todayValue > input.max
                        ? input.max
                        : month + '-01';
        focusDate(focusValue);
    };

    const emit = () => {
        input.dispatchEvent(new Event('input', { bubbles: true }));
        input.dispatchEvent(new Event('change', { bubbles: true }));
    };

    const select = (value) => {
        if (!inRange(value)) return;
        input.value = value;
        paintValue();
        emit();
        close(true);
    };

    const onClick = (event) => {
        const target = event.target.closest('button');
        if (!target) return;
        if (target === trigger) return opened ? close() : open();
        if (target.matches('[data-date-picker-previous]')) {
            month = addDateMonths(month + '-01', -1).slice(0, 7);
            return renderMonth();
        }
        if (target.matches('[data-date-picker-next]')) {
            month = addDateMonths(month + '-01', 1).slice(0, 7);
            return renderMonth();
        }
        if (target.matches('[data-date-picker-clear]')) {
            input.value = '';
            paintValue();
            emit();
            return close(true);
        }
        if (target.matches('[data-date-picker-day]')) select(target.dataset.datePickerDay);
    };

    const onKeydown = (event) => {
        const day = event.target.closest('[data-date-picker-day]');
        if (event.key === 'Escape' && opened) {
            event.preventDefault();
            return close(true);
        }
        if (!day) return;

        const current = day.dataset.datePickerDay;
        const parsed = parseIsoDate(current);
        const weekday = new Date(Date.UTC(parsed.year, parsed.month - 1, parsed.day)).getUTCDay();
        const movement = {
            ArrowLeft: -1,
            ArrowRight: 1,
            ArrowUp: -7,
            ArrowDown: 7,
            Home: -((weekday - weekStart + 7) % 7),
            End: 6 - ((weekday - weekStart + 7) % 7),
        }[event.key];

        if (movement !== undefined) {
            event.preventDefault();
            return focusDate(addDateDays(current, movement));
        }
        if (event.key === 'PageUp' || event.key === 'PageDown') {
            event.preventDefault();
            focusDate(addDateMonths(current, event.key === 'PageUp' ? -1 : 1));
        }
    };

    const onDocumentClick = (event) => {
        if (opened && !element.contains(event.target)) close();
    };
    const onState = () => queueMicrotask(() => {
        paintValue();
        renderMonth();
    });
    const onInvalid = (event) => {
        event.preventDefault();
        trigger.focus();
    };

    element.classList.add('is-enhanced');
    input.tabIndex = -1;
    input.setAttribute('aria-hidden', 'true');
    trigger.hidden = false;
    if (label) label.htmlFor = trigger.id;
    paintValue();
    renderMonth();

    element.addEventListener('click', onClick);
    element.addEventListener('keydown', onKeydown);
    input.addEventListener('input', paintValue);
    input.addEventListener('invalid', onInvalid);
    document.addEventListener('click', onDocumentClick);
    document.addEventListener('cg:state', onState);

    const off = () => {
        element.removeEventListener('click', onClick);
        element.removeEventListener('keydown', onKeydown);
        input.removeEventListener('input', paintValue);
        input.removeEventListener('invalid', onInvalid);
        document.removeEventListener('click', onDocumentClick);
        document.removeEventListener('cg:state', onState);
    };

    wired.set(element, true);
    bindings.add({ element, off });
}

export function bindDatePickers(root) {
    if (!root || !root.querySelectorAll) return;
    sweep();
    if (root.matches?.('[data-date-picker]')) wire(root);
    root.querySelectorAll('[data-date-picker]').forEach(wire);
}

document.addEventListener('cg:rendered', (event) => bindDatePickers(event.detail.root));

export default bindDatePickers;
