const wired = new WeakMap();
const bindings = new Set();
const allowedTags = new Set(['P', 'DIV', 'BR', 'STRONG', 'B', 'EM', 'I', 'U', 'S', 'UL', 'OL', 'LI', 'BLOCKQUOTE', 'PRE', 'CODE', 'H2', 'H3', 'H4', 'A']);

function safeHref(value) {
    const raw = String(value || '').trim();
    return raw.startsWith('/') || raw.startsWith('#') || raw.startsWith('?') || /^(https?|mailto|tel):/i.test(raw);
}

export function sanitizeEditorHtml(html) {
    const template = document.createElement('template');
    template.innerHTML = String(html || '');

    Array.from(template.content.querySelectorAll('*')).reverse().forEach((node) => {
        if (!allowedTags.has(node.tagName)) {
            if (['SCRIPT', 'STYLE', 'IFRAME', 'OBJECT', 'EMBED'].includes(node.tagName)) node.remove();
            else node.replaceWith(...node.childNodes);
            return;
        }

        Array.from(node.attributes).forEach((attribute) => {
            if (node.tagName !== 'A' || !['href', 'title', 'rel'].includes(attribute.name)) {
                node.removeAttribute(attribute.name);
            }
        });

        if (node.tagName === 'A') {
            if (!safeHref(node.getAttribute('href'))) node.removeAttribute('href');
            node.setAttribute('rel', 'noopener noreferrer');
        }
    });

    return template.innerHTML;
}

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
    const editor = element.querySelector(':scope [data-rich-text-content]');
    const value = element.querySelector(':scope [data-rich-text-value]');
    const toolbar = element.querySelector(':scope .cg-rich-text-editor__toolbar');
    const count = element.querySelector(':scope [data-rich-text-count]');
    const maxLength = Number.parseInt(element.dataset.richTextMaxlength || '0', 10);
    let serverInvalid = element.dataset.richTextServerInvalid === 'true';

    if (!editor || !value) return;

    const validate = () => {
        const length = (editor.textContent || '').length;
        const empty = (editor.textContent || '').trim() === '';
        value.setCustomValidity(value.required && empty
            ? '請輸入內容。'
            : maxLength > 0 && length > maxLength
                ? `內容不可超過 ${maxLength} 個字元。`
                : '');
        editor.setAttribute('aria-invalid', serverInvalid || value.validationMessage ? 'true' : 'false');
        if (count) count.textContent = `${length} / ${maxLength}`;
    };

    const sync = (change = false) => {
        serverInvalid = false;
        value.value = sanitizeEditorHtml(editor.innerHTML);
        validate();
        value.dispatchEvent(new Event(change ? 'change' : 'input', { bubbles: true }));
    };

    const paint = () => {
        if (document.activeElement === editor) return;
        const sanitized = sanitizeEditorHtml(value.value);
        if (editor.innerHTML !== sanitized) editor.innerHTML = sanitized;
        validate();
    };

    const commands = {
        bold: ['bold'], italic: ['italic'], underline: ['underline'], strike: ['strikeThrough'],
        heading2: ['formatBlock', 'H2'], heading3: ['formatBlock', 'H3'],
        bulletList: ['insertUnorderedList'], orderedList: ['insertOrderedList'],
        blockquote: ['formatBlock', 'BLOCKQUOTE'], code: ['formatBlock', 'PRE'],
        undo: ['undo'], redo: ['redo'], clear: ['removeFormat'],
    };

    const onToolbarMouseDown = (event) => {
        if (event.target.closest('[data-rich-text-command]')) event.preventDefault();
    };
    const onToolbarClick = (event) => {
        const button = event.target.closest('[data-rich-text-command]');
        const command = button ? commands[button.dataset.richTextCommand] : null;
        if (!command) return;
        editor.focus({ preventScroll: true });
        document.execCommand(command[0], false, command[1] || null);
        sync();
    };
    const onPaste = (event) => {
        event.preventDefault();
        document.execCommand('insertText', false, event.clipboardData?.getData('text/plain') || '');
    };
    const onDrop = (event) => event.preventDefault();
    const onInvalid = (event) => {
        event.preventDefault();
        editor.focus();
    };
    const onState = () => queueMicrotask(paint);
    const onInput = () => sync();
    const onBlur = () => sync(true);

    editor.addEventListener('input', onInput);
    editor.addEventListener('blur', onBlur);
    editor.addEventListener('paste', onPaste);
    editor.addEventListener('drop', onDrop);
    value.addEventListener('input', paint);
    value.addEventListener('invalid', onInvalid);
    toolbar?.addEventListener('mousedown', onToolbarMouseDown);
    toolbar?.addEventListener('click', onToolbarClick);
    document.addEventListener('cg:state', onState);
    paint();

    const off = () => {
        editor.removeEventListener('input', onInput);
        editor.removeEventListener('blur', onBlur);
        editor.removeEventListener('paste', onPaste);
        editor.removeEventListener('drop', onDrop);
        value.removeEventListener('input', paint);
        value.removeEventListener('invalid', onInvalid);
        toolbar?.removeEventListener('mousedown', onToolbarMouseDown);
        toolbar?.removeEventListener('click', onToolbarClick);
        document.removeEventListener('cg:state', onState);
    };

    wired.set(element, true);
    bindings.add({ element, off });
}

export function bindRichTextEditors(root) {
    if (!root || !root.querySelectorAll) return;
    sweep();
    if (root.matches?.('[data-rich-text-editor]')) wire(root);
    root.querySelectorAll('[data-rich-text-editor]').forEach(wire);
}

document.addEventListener('cg:rendered', (event) => bindRichTextEditors(event.detail.root));

export default bindRichTextEditors;
