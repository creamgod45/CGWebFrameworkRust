const wired = new WeakSet();

function wire(link) {
    if (wired.has(link)) {
        return;
    }

    link.addEventListener('click', (event) => {
        const id = (link.dataset.skipLink || '').trim();
        const target = id ? document.getElementById(id) : null;

        if (!target) {
            return;
        }

        event.preventDefault();
        const temporary = !target.hasAttribute('tabindex');

        if (temporary) {
            target.setAttribute('tabindex', '-1');
            target.dataset.skipLinkFocus = 'temporary';
            target.addEventListener('blur', () => {
                if (target.dataset.skipLinkFocus === 'temporary') {
                    target.removeAttribute('tabindex');
                    delete target.dataset.skipLinkFocus;
                }
            }, { once: true });
        }

        try {
            target.focus({ preventScroll: true });
        } catch {
            target.focus();
        }

        target.scrollIntoView({ block: 'start', behavior: 'auto' });
    });

    wired.add(link);
}

export function bindSkipLinks(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    if (root.matches?.('[data-skip-link]')) {
        wire(root);
    }

    root.querySelectorAll('[data-skip-link]').forEach((link) => wire(link));
}

document.addEventListener('cg:rendered', (event) => bindSkipLinks(event.detail.root));

export default bindSkipLinks;
