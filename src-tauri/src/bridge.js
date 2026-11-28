// window.__NEXZORA_DESKTOP__ for https://plan.nexzora.lk (Tauri
// initialization script: runs before any page script, main frame only).
// Contract: nexzora-planner/src/lib/desktop-bridge.ts (NexzoraDesktopBridge).
// The three NZ placeholders below are filled in by src/bridge.rs.
(() => {
  'use strict';

  const PLANNER_ORIGIN = __NZ_PLANNER_ORIGIN__;
  const VERSION = __NZ_VERSION__;
  const BLOCK_DEVTOOLS = __NZ_BLOCK_DEVTOOLS__;
  const PLATFORM = 'windows';

  // Only the planner itself gets the bridge (the Rust navigation guard
  // already keeps everything else out of this window).
  if (window.location.origin !== PLANNER_ORIGIN || window.top !== window) return;

  // Release builds: no inspector shortcuts, no view-source, no page context
  // menu (text fields keep cut / copy / paste).
  if (BLOCK_DEVTOOLS) {
    window.addEventListener(
      'keydown',
      (event) => {
        const key = String(event.key || '').toLowerCase();
        const ctrl = event.ctrlKey || event.metaKey;
        if (key === 'f12' || (ctrl && event.shiftKey && ['i', 'j', 'c', 'k'].includes(key)) || (ctrl && key === 'u')) {
          event.preventDefault();
          event.stopImmediatePropagation();
        }
      },
      true,
    );
    window.addEventListener(
      'contextmenu',
      (event) => {
        const target = event.target;
        if (target && target.closest && target.closest('input, textarea, [contenteditable=""], [contenteditable="true"]')) return;
        event.preventDefault();
      },
      true,
    );
  }

  const internals = window.__TAURI_INTERNALS__;
  if (!internals || typeof internals.invoke !== 'function' || typeof internals.transformCallback !== 'function') return;
  // Kept here: a page script that later swaps the globals changes nothing.
  const invoke = internals.invoke.bind(internals);
  const transformCallback = internals.transformCallback.bind(internals);
  const call = (command, args) => invoke(command, args || {});
  const done = () => undefined;

  // Tauri event subscription; returns an unsubscribe right away (the
  // listener id arrives asynchronously).
  const on = (event, handler) => {
    let eventId = null;
    let stopped = false;
    const release = () => {
      if (eventId === null) return;
      const id = eventId;
      eventId = null;
      try {
        const plugin = window.__TAURI_EVENT_PLUGIN_INTERNALS__;
        if (plugin && typeof plugin.unregisterListener === 'function') plugin.unregisterListener(event, id);
      } catch (_) {
        // Ignore.
      }
      invoke('plugin:event|unlisten', { event, eventId: id }).catch(done);
    };
    const callbackId = transformCallback((message) => {
      if (stopped) return;
      try {
        handler(message ? message.payload : undefined);
      } catch (_) {
        // A failing page handler must not break the event loop.
      }
    });
    invoke('plugin:event|listen', { event, target: { kind: 'Any' }, handler: callbackId })
      .then((id) => {
        eventId = id;
        if (stopped) release();
      })
      .catch(done);
    return () => {
      stopped = true;
      release();
    };
  };

  const MINI_ACTIONS = new Set(['toggle', 'stop', 'open-main']);

  const bridge = {
    version: VERSION,
    platform: PLATFORM,
    startDesktopLogin: () => call('start_desktop_login').then(done),
    consumePendingAuth: () =>
      call('consume_pending_auth').then((value) =>
        value && typeof value === 'object'
          ? { code: String(value.code), codeVerifier: String(value.codeVerifier), state: String(value.state) }
          : null,
      ),
    onAuthReady: (cb) => on('nexzora:auth-ready', () => cb()),
    onQuickAdd: (cb) => on('nexzora:quick-add', () => cb()),
    onOpenFocus: (cb) => on('nexzora:open-focus', () => cb()),
    syncFocusState: (state) => {
      const s = state || {};
      return call('sync_focus_state', {
        focus: {
          active: s.active === true,
          running: s.running === true,
          taskTitle: String(s.taskTitle || ''),
          remainingSeconds: Number(s.remainingSeconds) || 0,
          totalSeconds: Number(s.totalSeconds) || 0,
          mode: s.mode === 'break' ? 'break' : 'focus',
        },
      }).then(done);
    },
    setMiniFocusVisible: (visible) => call('set_mini_focus_visible', { visible: visible === true }).then(done),
    onMiniFocusAction: (cb) =>
      on('nexzora:mini-focus-action', (action) => {
        if (MINI_ACTIONS.has(action)) cb(action);
      }),
    notify: (title, body) => call('notify', { title: String(title), body: String(body) }).then(done),
    getAutostart: () => call('get_autostart').then((value) => value === true),
    setAutostart: (enabled) => call('set_autostart', { enabled: enabled === true }).then((value) => value === true),
    checkForUpdate: () =>
      call('check_for_update').then((result) => {
        const info = { available: Boolean(result && result.available === true) };
        if (result && typeof result.version === 'string') info.version = result.version;
        if (result && typeof result.notes === 'string') info.notes = result.notes;
        return info;
      }),
    installUpdate: () => call('install_update').then(done),
    openExternal: (url) => call('open_external', { url: String(url) }).then(done),
  };

  Object.defineProperty(window, '__NEXZORA_DESKTOP__', {
    value: Object.freeze(bridge),
    enumerable: false,
    configurable: false,
    writable: false,
  });
})();
