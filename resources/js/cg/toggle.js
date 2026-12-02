const wired = new WeakSet();

function wire(element) {
    if (wired.has(element) || !element.hasAttribute('data-toggle-readonly')) {
        return;
    }

    element.addEventListener('click', (event) => event.preventDefault());
    wired.add(element);
}

export function bindToggles(root) {
    if (!root || !root.querySelectorAll) {
        return;
    }

    if (root.matches?.('[data-component="toggle"]')) {
        wire(root);
    }

    root.querySelectorAll('[data-component="toggle"]').forEach(wire);
}

document.addEventListener('cg:rendered', (event) => bindToggles(event.detail.root));

export default bindToggles;
