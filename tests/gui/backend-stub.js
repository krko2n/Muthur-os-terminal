// Stands in for the Rust backend, so the real interface runs in a browser.
// Loaded before the app. `window.__override` replaces single commands and
// `window.__calls` records every call.
(() => {
  const callbacks = new Map();
  const listeners = new Map();
  const folders = new Map();
  let nextId = 1;
  const emit = (event, payload) => {
    for (const [id, name] of listeners) if (name === event) callbacks.get(id)?.({ event, id, payload });
  };
  const home = '/home/tester';
  const entry = (name, is_dir = false) => ({ name, path: `${home}/${name}`, is_dir, size: 2048, modified: 1 });

  const commands = {
    get_render_profile: () => ({ safeRender: false, terminalWebgl: false }),
    get_session_info: () => ({ user: 'tester', home, launchFolder: null }),
    get_system_stats: () => ({
      cpu_usage: 12, memory_used: 4e9, memory_total: 16e9, uptime: 3600, battery: null,
      processes: [{ pid: 1, name: 'systemd', cpu_usage: 0, memory: 1 }],
      network: { rx_speed: 1000, tx_speed: 1000 },
      disk: [{ name: 'sda1', mount_point: '/', total: 10, available: 5, used_percent: 50 }],
    }),
    get_hardware_info: () => ({ manufacturer: 'Test', model: 'Bench', chassis: 'Desktop' }),
    get_offline_pack_status: () => ({ status: 'missing', path: `${home}/offline`, sizeBytes: 0, modules: {}, maps: [] }),
    get_ai_status: () => ({ online: false, model: 'none' }),
    list_directory: () => [entry('Documents', true), entry('notes.md')],
    create_terminal_session: ({ cwd }) => {
      const id = `shell-${nextId++}`;
      folders.set(id, cwd || home);
      return id;
    },
    attach_terminal_session: ({ sessionId }) => {
      setTimeout(() => emit(`terminal-cwd-${sessionId}`, folders.get(sessionId) ?? home), 10);
      setTimeout(() => emit(`terminal-output-${sessionId}`, 'tester:~$ '), 20);
    },
    fetch_json: () => { throw new Error('offline'); },
    fetch_url_structured: ({ url }) => ({
      title: url, url,
      links: [{ id: 1, url: 'https://next.test/', text: 'Next page' }],
      blocks: [{ type: 'Paragraph', text: 'Continue on the [1] Next page now.' }],
    }),
  };

  window.__calls = [];
  window.__emit = emit;
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { windowLabel: 'main', label: 'main' } },
    transformCallback(callback) {
      const id = nextId++;
      callbacks.set(id, callback);
      return id;
    },
    unregisterCallback: (id) => callbacks.delete(id),
    async invoke(command, args) {
      if (command === 'plugin:event|listen') {
        listeners.set(args.handler, args.event);
        return args.handler;
      }
      if (command.startsWith('plugin:')) return null;
      window.__calls.push([command, args]);
      const handler = window.__override?.[command] ?? commands[command];
      return handler ? (await handler(args)) ?? null : null;
    },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
})();
