// IRClassic Web — estado persistente (localStorage), servidores, temas,
// preferencias de interfaz, credenciales de IA y configuración de archivos.

export const STORAGE_KEY = 'irclassic-web:state:v1';

export const THEME_COLOR_KEYS = [
  'background',
  'bubble',
  'border',
  'accent',
  'text',
  'mention'
];

export const THEME_PRESETS = {
  'IRClassic Dark': {
    background: '#151417',
    bubble: '#222026',
    border: '#35313a',
    accent: '#a68c44',
    text: '#ece8e1',
    mention: '#e6c15c'
  },
  Terminal: {
    background: '#000000',
    bubble: '#0b100b',
    border: '#1d2b1d',
    accent: '#39d353',
    text: '#d7ffd9',
    mention: '#ffe066'
  },
  Midnight: {
    background: '#0f1420',
    bubble: '#192235',
    border: '#2c3a57',
    accent: '#7aa2f7',
    text: '#dce6f5',
    mention: '#f0c674'
  },
  'Warm Paper': {
    background: '#f3ead9',
    bubble: '#fffaf0',
    border: '#d9c7a7',
    accent: '#a68c44',
    text: '#352a1f',
    mention: '#b45309'
  }
};

export const DEFAULT_THEME_NAME = 'IRClassic Dark';

export const FONT_PRESETS = {
  system: {
    label: 'Sistema (Sans-serif)',
    stack: 'ui-sans-serif, system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif'
  },
  mono: {
    label: 'Monoespaciada (Terminal)',
    stack: 'ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace'
  },
  rounded: {
    label: 'Moderna (Redondeada)',
    stack: '"Nunito", "Quicksand", "Segoe UI", system-ui, sans-serif'
  },
  serif: {
    label: 'Clásica (Serif)',
    stack: 'ui-serif, Georgia, Cambria, "Times New Roman", Times, serif'
  }
};

// Servidores preconfigurados por defecto con WebSocket directo: Libera y Mango.
export const DEFAULT_SERVERS = [
  {
    id: 'libera',
    name: 'Libera',
    host: 'web.libera.chat',
    port: 443,
    tls: true,
    websocket: true,
    wsUrl: 'wss://web.libera.chat/webirc/websocket/',
    nick: 'irclassic',
    channels: '#irclassic',
    saslUser: '',
    saslPass: '',
    postCommand: '',
    autoConnect: true
  },
  {
    id: 'mango',
    name: 'Mango',
    host: 'irc.mangoirc.chat',
    port: 443,
    tls: true,
    websocket: true,
    wsUrl: 'wss://irc.mangoirc.chat/',
    nick: 'Guest',
    channels: '#mango',
    saslUser: '',
    saslPass: '',
    postCommand: '',
    autoConnect: true
  }
];

export function blankServer(overrides = {}) {
  return {
    id: '',
    name: '',
    host: '',
    port: 6697,
    tls: true,
    websocket: false,
    wsUrl: '',
    nick: '',
    channels: '',
    saslUser: '',
    saslPass: '',
    postCommand: '',
    autoConnect: true,
    ...overrides
  };
}

export function uid(prefix = 'id') {
  const cryptoObj = typeof crypto !== 'undefined' ? crypto : null;
  if (cryptoObj && typeof cryptoObj.randomUUID === 'function') {
    return `${prefix}-${cryptoObj.randomUUID()}`;
  }
  return `${prefix}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
}

export function createDefaultState() {
  const servers = DEFAULT_SERVERS.map((server) => ({ ...server }));
  return {
    version: 1,
    servers,
    activeServerId: '',
    activeBuffers: {},
    settings: {
      serversZone: { visibility: 'always', side: 'left', open: true },
      usersZone: { visibility: 'always', side: 'right', open: true },
      emojiZone: { visibility: 'auto', side: 'right', open: false },
      inbox: { visibility: 'always', side: 'right', open: true },
      timestamps: true,
      topicBubble: true,
      hideEvents: false,
      emojiSize: 50
    },
    theme: {
      preset: DEFAULT_THEME_NAME,
      colors: { ...THEME_PRESETS[DEFAULT_THEME_NAME] },
      fontFamily: 'system',
      fontSize: 17
    },
    ai: {
      url: '',
      model: '',
      apiKey: ''
    },
    upload: {
      provider: 'litterbox',
      apiKey: '',
      customUrl: '',
      litterboxTime: '72h',
      autoUpload: true
    },
    notifications: {
      enabled: false
    },
    recentEmojis: [],
    sentHistory: [],
    ignored: []
  };
}

function isObject(value) {
  return Boolean(value) && typeof value === 'object' && !Array.isArray(value);
}

function cleanHex(value, fallback) {
  if (typeof value !== 'string') return fallback;
  const trimmed = value.trim();
  if (/^#[0-9a-fA-F]{6}$/.test(trimmed)) return trimmed.toLowerCase();
  if (/^#[0-9a-fA-F]{3}$/.test(trimmed)) {
    return (
      '#' +
      trimmed
        .slice(1)
        .split('')
        .map((c) => c + c)
        .join('')
    ).toLowerCase();
  }
  return fallback;
}

function normalizeServer(raw, index) {
  const base = blankServer();
  if (!isObject(raw)) {
    return blankServer({ id: uid('srv'), name: `Servidor ${index + 1}` });
  }
  const portNumber = Number.parseInt(raw.port, 10);
  const merged = {
    ...base,
    ...raw,
    id: typeof raw.id === 'string' && raw.id.trim() ? raw.id.trim() : uid('srv'),
    name: String(raw.name ?? '').trim() || `Servidor ${index + 1}`,
    host: String(raw.host ?? '').trim(),
    port: Number.isFinite(portNumber) && portNumber > 0 && portNumber <= 65535
      ? portNumber
      : base.port,
    tls: raw.tls === undefined ? base.tls : Boolean(raw.tls),
    websocket: raw.websocket === undefined
      ? Boolean(raw.use_websocket)
      : Boolean(raw.websocket),
    wsUrl: String(raw.wsUrl ?? raw.websocket_url ?? '').trim(),
    nick: String(raw.nick ?? raw.nickname ?? '').trim() || 'Guest',
    channels: Array.isArray(raw.channels)
      ? raw.channels.map((c) => String(c)).join(', ')
      : String(raw.channels ?? '').trim(),
    saslUser: String(raw.saslUser ?? '').trim(),
    saslPass: String(raw.saslPass ?? ''),
    postCommand: String(raw.postCommand ?? '').trim(),
    autoConnect: Boolean(raw.autoConnect)
  };
  return merged;
}

function normalizeZone(raw, defaults) {
  const source = isObject(raw) ? raw : {};
  return {
    visibility: source.visibility === 'auto' || source.visibility === 'always'
      ? source.visibility
      : defaults.visibility,
    side: source.side === 'left' || source.side === 'right' ? source.side : defaults.side,
    open: source.open === undefined ? defaults.open : Boolean(source.open)
  };
}

export function normalizeState(raw) {
  const defaults = createDefaultState();
  if (!isObject(raw)) return defaults;

  const state = createDefaultState();

  if (Array.isArray(raw.servers)) {
    const seen = new Set();
    state.servers = raw.servers.map((server, index) => {
      const normalized = normalizeServer(server, index);
      if (seen.has(normalized.id)) normalized.id = uid('srv');
      seen.add(normalized.id);
      return normalized;
    });
  }

  if (typeof raw.activeServerId === 'string') {
    state.activeServerId = raw.activeServerId;
  }

  state.activeBuffers = {};
  if (isObject(raw.activeBuffers)) {
    for (const [serverId, key] of Object.entries(raw.activeBuffers)) {
      if (typeof key === 'string' && key) state.activeBuffers[serverId] = key;
    }
  }

  const settings = isObject(raw.settings) ? raw.settings : {};
  state.settings.serversZone = normalizeZone(settings.serversZone, defaults.settings.serversZone);
  state.settings.usersZone = normalizeZone(settings.usersZone, defaults.settings.usersZone);
  state.settings.emojiZone = normalizeZone(settings.emojiZone, defaults.settings.emojiZone);
  state.settings.inbox = normalizeZone(settings.inbox, defaults.settings.inbox);
  state.settings.timestamps = settings.timestamps === undefined
    ? true
    : Boolean(settings.timestamps);
  state.settings.topicBubble = settings.topicBubble === undefined
    ? true
    : Boolean(settings.topicBubble);
  state.settings.hideEvents = Boolean(settings.hideEvents);
  const rawEmojiSize = Number(settings.emojiSize);
  state.settings.emojiSize = Number.isFinite(rawEmojiSize)
    ? Math.min(60, Math.max(40, Math.round(rawEmojiSize)))
    : 50;

  // Compatibilidad con posibles claves planas antiguas.
  if (typeof settings.serversSide === 'string') state.settings.serversZone.side = settings.serversSide === 'right' ? 'right' : 'left';
  if (typeof settings.usersSide === 'string') state.settings.usersZone.side = settings.usersSide === 'right' ? 'right' : 'left';
  if (typeof settings.inboxSide === 'string') state.settings.inbox.side = settings.inboxSide === 'right' ? 'right' : 'left';

  const theme = isObject(raw.theme) ? raw.theme : {};
  const presetName = typeof theme.preset === 'string' && THEME_PRESETS[theme.preset]
    ? theme.preset
    : DEFAULT_THEME_NAME;
  const presetColors = THEME_PRESETS[presetName];
  const rawColors = isObject(theme.colors) ? theme.colors : {};
  const fontFamily = typeof theme.fontFamily === 'string' && FONT_PRESETS[theme.fontFamily]
    ? theme.fontFamily
    : 'system';
  const rawFontSize = theme.fontSize === undefined || theme.fontSize === null || theme.fontSize === ''
    ? 17
    : Number(theme.fontSize);
  state.theme = {
    preset: presetName,
    colors: {
      background: cleanHex(rawColors.background, presetColors.background),
      bubble: cleanHex(rawColors.bubble, presetColors.bubble),
      border: cleanHex(rawColors.border, presetColors.border),
      accent: cleanHex(rawColors.accent, presetColors.accent),
      text: cleanHex(rawColors.text, presetColors.text),
      mention: cleanHex(rawColors.mention, presetColors.mention)
    },
    fontFamily,
    fontSize: Number.isFinite(rawFontSize)
      ? Math.min(22, Math.max(13, Math.round(rawFontSize)))
      : 17
  };

  const ai = isObject(raw.ai) ? raw.ai : {};
  state.ai = {
    url: String(ai.url ?? '').trim(),
    model: String(ai.model ?? '').trim(),
    apiKey: String(ai.apiKey ?? '').trim()
  };

  const upload = isObject(raw.upload) ? raw.upload : {};
  const providers = ['litterbox', 'imagekit', 'imgbb', 'custom'];
  state.upload = {
    provider: providers.includes(upload.provider) ? upload.provider : 'litterbox',
    apiKey: String(upload.apiKey ?? upload.imgbbKey ?? '').trim(),
    customUrl: String(upload.customUrl ?? upload.url ?? '').trim(),
    litterboxTime: String(upload.litterboxTime ?? '72h').trim() || '72h',
    autoUpload: upload.autoUpload === undefined ? true : Boolean(upload.autoUpload)
  };

  const notifications = isObject(raw.notifications) ? raw.notifications : {};
  state.notifications = { enabled: Boolean(notifications.enabled) };

  state.recentEmojis = Array.isArray(raw.recentEmojis)
    ? raw.recentEmojis.filter((e) => typeof e === 'string').slice(0, 30)
    : [];

  state.sentHistory = Array.isArray(raw.sentHistory)
    ? raw.sentHistory
        .filter((item) => typeof item === 'string' && item.trim())
        .slice(-20)
    : [];

  state.ignored = Array.isArray(raw.ignored)
    ? raw.ignored.filter((n) => typeof n === 'string')
    : [];

  // No autoseleccionar servidor ni buffer: el lienzo central inicia vacío hasta
  // que el usuario elija un elemento de la lista o abra Configuración.
  if (state.activeServerId && !state.servers.some((s) => s.id === state.activeServerId)) {
    state.activeServerId = '';
  }

  return state;
}

let currentState = null;
const listeners = new Set();

function readStorage() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    return JSON.parse(raw);
  } catch (error) {
    console.warn('IRClassic Web: no se pudo leer localStorage', error);
    return null;
  }
}

export function loadState() {
  currentState = normalizeState(readStorage());
  saveState();
  return currentState;
}

export function saveState() {
  if (!currentState) return;
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(currentState));
  } catch (error) {
    console.warn('IRClassic Web: no se pudo guardar localStorage', error);
  }
}

export function getState() {
  if (!currentState) currentState = normalizeState(readStorage());
  return currentState;
}

export function updateState(mutator, options = {}) {
  const state = getState();
  if (typeof mutator === 'function') {
    mutator(state);
  }
  saveState();
  const meta = { silent: Boolean(options.silent) };
  for (const listener of [...listeners]) {
    try {
      listener(state, meta);
    } catch (error) {
      console.error('IRClassic Web: error en listener de estado', error);
    }
  }
  return state;
}

export function subscribe(listener) {
  if (typeof listener !== 'function') return () => {};
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function aiReady(ai) {
  if (!isObject(ai)) return false;
  return Boolean(
    String(ai.url ?? '').trim() &&
    String(ai.model ?? '').trim() &&
    String(ai.apiKey ?? '').trim()
  );
}

export function activeServer(state = getState()) {
  return state.servers.find((server) => server.id === state.activeServerId) || state.servers[0] || null;
}

export function newServer(overrides = {}) {
  return blankServer(overrides);
}
