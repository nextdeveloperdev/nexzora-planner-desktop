// Shared by the bundled windows (mini focus bar, offline screen): a small
// IPC wrapper and the release guard (no context menu or inspector keys).
(() => {
  'use strict';

  window.addEventListener(
    'keydown',
    (event) => {
      const key = String(event.key || '').toLowerCase();
      const ctrl = event.ctrlKey || event.metaKey;
      if (
        key === 'f12' ||
        key === 'f5' ||
        (ctrl && ['r', 'u', 'p', 's', 'f', 'g'].includes(key)) ||
        (ctrl && event.shiftKey && ['i', 'j', 'c', 'k'].includes(key))
      ) {
        event.preventDefault();
        event.stopImmediatePropagation();
      }
    },
    true,
  );
  window.addEventListener('contextmenu', (event) => event.preventDefault(), true);
  window.addEventListener('dragstart', (event) => event.preventDefault(), true);

  const internals = window.__TAURI_INTERNALS__;
  const invoke = (command, args) =>
    internals && typeof internals.invoke === 'function'
      ? internals.invoke(command, args || {})
      : Promise.reject(new Error('IPC unavailable'));

  const listen = (event, handler) => {
    if (!internals || typeof internals.transformCallback !== 'function') return;
    const handlerId = internals.transformCallback((message) => {
      try {
        handler(message ? message.payload : undefined);
      } catch (_) {
        // Ignore.
      }
    });
    invoke('plugin:event|listen', { event, target: { kind: 'Any' }, handler: handlerId }).catch(() => undefined);
  };

  Object.defineProperty(window, 'nz', { value: Object.freeze({ invoke, listen }), writable: false, configurable: false });
})();
