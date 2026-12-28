// IRClassic Web — punto de entrada: gestiona servidores, buffers en memoria,
// eventos IRC, envío de comandos y registro del Service Worker.

import {
  getState,
  updateState,
  subscribe,
  uid,
  blankServer
} from './state.js';
import { IrcClient, isChannelName } from './irc.js';
import { initUI } from './ui.js';
import { showNotification, notificationPermission } from './addons.js';

const runtimes = new Map();
let reconciling = false;

function connectionFingerprint(server) {
  return JSON.stringify({
    host: server.host,
    port: server.port,
    tls: Boolean(server.tls),
    websocket: Boolean(server.websocket),
    wsUrl: server.wsUrl,
    nick: server.nick,
    channels: server.channels,
    saslUser: server.saslUser,
    saslPass: server.saslPass,
    postCommand: server.postCommand
  });
}

function createRuntime(server) {
  return {
    id: server.id,
    config: { ...server },
    fingerprint: connectionFingerprint(server),
    status: 'disconnected',
    statusText: '',
    client: null,
    nick: server.nick || 'Guest',
    buffers: new Map(),
    autoOpened: false
  };
}

function createBuffer(kind, name, key) {
  return {
    key,
    kind,
    name,
    topic: '',
    users: new Map(),
    messages: [],
    unread: 0,
    mention: 0,
    joined: kind === 'server',
    draft: ''
  };
}

function ensureServerBuffer(rt) {
  let buffer = rt.buffers.get('@server');
  if (!buffer) {
    buffer = createBuffer('server', rt.config?.name || 'Servidor', '@server');
    rt.buffers.set('@server', buffer);
  } else if (rt.config?.name) {
    buffer.name = rt.config.name;
  }
  return buffer;
}

function ensureChannelBuffer(rt, channel) {
  const key = String(channel || '').toLowerCase();
  let buffer = rt.buffers.get(key);
  if (!buffer) {
    buffer = createBuffer('channel', channel, key);
    rt.buffers.set(key, buffer);
  } else {
    buffer.name = channel;
  }
  return buffer;
}

function ensureQueryBuffer(rt, nick) {
  const key = `pm:${String(nick || '').toLowerCase()}`;
  let buffer = rt.buffers.get(key);
  if (!buffer) {
    buffer = createBuffer('query', nick, key);
    rt.buffers.set(key, buffer);
  } else {
    buffer.name = nick;
  }
  return buffer;
}

function addMessage(buffer, message) {
  buffer.messages.push(message);
  if (buffer.messages.length > 600) {
    buffer.messages.splice(0, buffer.messages.length - 600);
  }
  return message;
}

function addSystem(rt, key, text, type = 'system') {
  const buffer = rt.buffers.get(key);
  if (!buffer) return null;
  return addMessage(buffer, {
    id: uid('m'),
    time: Date.now(),
    nick: '',
    text,
    type,
    self: false,
    tags: {}
  });
}

function addServerSystem(rt, text, type = 'system') {
  ensureServerBuffer(rt);
  return addSystem(rt, '@server', text, type);
}

function setActiveBuffer(serverId, key) {
  updateState((state) => {
    state.activeServerId = serverId;
    if (!state.activeBuffers) state.activeBuffers = {};
    state.activeBuffers[serverId] = key;
  });
}

function escapeRegExp(value) {
  return String(value).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function isMentioned(text, nick) {
  if (!nick) return false;
  try {
    const pattern = new RegExp(`(^|[^A-Za-z0-9_\\-\\[\\]\\\\\`^{}|])${escapeRegExp(nick)}([^A-Za-z0-9_\\-\\[\\]\\\\\`^{}|]|$)`, 'i');
    return pattern.test(text);
  } catch (_) {
    return text.toLowerCase().includes(nick.toLowerCase());
  }
}

// ---------------------------------------------------------------------------
// Eventos IRC
// ---------------------------------------------------------------------------

function handleIncomingMessage(rt, payload) {
  const { target, nick, text, tags, time, type } = payload;
  const self = nick.toLowerCase() === String(rt.nick || '').toLowerCase();
  let buffer;

  if (payload.isChannel) {
    buffer = ensureChannelBuffer(rt, target);
  } else {
    // Avisos previos al registro (NOTICE * :*** Looking up your hostname…)
    if (target === '*' || target.toUpperCase() === 'AUTH') return;
    const partner = target.toLowerCase() === String(rt.nick || '').toLowerCase() ? nick : target;
    if (!partner) return;
    buffer = ensureQueryBuffer(rt, partner);
  }

  const message = addMessage(buffer, {
    id: uid('m'),
    time: time || Date.now(),
    nick,
    text,
    type: type || 'chat',
    self,
    tags: tags || {}
  });

  const state = getState();
  const activeKey = state.activeServerId === rt.id
    ? state.activeBuffers[rt.id] || '@server'
    : null;
  const isActive = activeKey === buffer.key;
  const mention = !self && isMentioned(text, rt.nick);

  if (!self && !isActive) {
    buffer.unread += 1;
    if (mention || buffer.kind === 'query') buffer.mention += 1;
  }

  if (
    !self &&
    state.notifications.enabled &&
    notificationPermission() === 'granted' &&
    (buffer.kind === 'query' || mention) &&
    (document.hidden || !isActive)
  ) {
    const where = buffer.kind === 'query' ? nick : buffer.name;
    const preview = type === 'action'
      ? `* ${nick} ${text}`
      : type === 'notice'
        ? `-${nick}- ${text}`
        : `${nick}: ${text}`;
    showNotification(`${rt.config.name} · ${where}`, preview, {
      tag: `${rt.id}:${buffer.key}`,
      onClick: () => openBuffer(rt.id, buffer.key)
    });
  }

  app.ui?.render();
}

function handleJoin(rt, payload) {
  const channel = payload.channel;
  const key = channel.toLowerCase();
  const existing = rt.buffers.get(key);
  const buffer = ensureChannelBuffer(rt, channel);
  if (payload.self) {
    buffer.joined = true;
    addSystem(rt, key, `Te has unido a ${channel}`, 'system');
    const state = getState();
    if (
      state.activeServerId === rt.id &&
      (state.activeBuffers[rt.id] || '@server') === '@server' &&
      !rt.autoOpened
    ) {
      rt.autoOpened = true;
      updateState((st) => {
        st.activeBuffers[rt.id] = key;
      });
    }
  } else if (existing || buffer.joined) {
    const lower = payload.nick.toLowerCase();
    const previous = buffer.users.get(lower);
    buffer.users.set(lower, { nick: payload.nick, modes: previous?.modes || '' });
    if (buffer.joined) {
      addSystem(rt, key, `${payload.nick} se ha unido a ${channel}`, 'join');
    }
  }
  app.ui?.render();
}

function handlePart(rt, payload) {
  const key = payload.channel.toLowerCase();
  const buffer = rt.buffers.get(key);
  if (!buffer) return;
  if (payload.self) {
    rt.buffers.delete(key);
    const state = getState();
    if (state.activeServerId === rt.id && (state.activeBuffers[rt.id] || '@server') === key) {
      addServerSystem(rt, `Has salido de ${buffer.name}`, 'system');
      setActiveBuffer(rt.id, '@server');
    } else {
      addServerSystem(rt, `Has salido de ${buffer.name}`, 'system');
      app.ui?.render();
    }
    return;
  }
  buffer.users.delete(payload.nick.toLowerCase());
  if (buffer.joined) {
    addSystem(
      rt,
      key,
      `${payload.nick} ha salido${payload.reason ? ` (${payload.reason})` : ''}`,
      'part'
    );
  }
  app.ui?.render();
}

function handleKick(rt, payload) {
  const key = payload.channel.toLowerCase();
  const buffer = rt.buffers.get(key);
  if (!buffer) return;
  if (payload.self) {
    rt.buffers.delete(key);
    addServerSystem(
      rt,
      `${payload.nick} te ha expulsado de ${buffer.name}${payload.reason ? ` (${payload.reason})` : ''}`,
      'error'
    );
    const state = getState();
    if (state.activeServerId === rt.id && (state.activeBuffers[rt.id] || '@server') === key) {
      setActiveBuffer(rt.id, '@server');
    } else {
      app.ui?.render();
    }
    return;
  }
  buffer.users.delete(payload.victim.toLowerCase());
  if (buffer.joined) {
    addSystem(
      rt,
      key,
      `${payload.victim} fue expulsado por ${payload.nick}${payload.reason ? ` (${payload.reason})` : ''}`,
      'kick'
    );
  }
  app.ui?.render();
}

function handleQuit(rt, payload) {
  const lower = payload.nick.toLowerCase();
  let changed = false;
  for (const [key, buffer] of rt.buffers) {
    if (buffer.kind !== 'channel') continue;
    if (buffer.users.delete(lower)) {
      changed = true;
      if (buffer.joined) {
        addSystem(
          rt,
          key,
          `${payload.nick} se ha desconectado${payload.reason ? ` (${payload.reason})` : ''}`,
          'quit'
        );
      }
    }
  }
  if (changed) app.ui?.render();
}

function handleNick(rt, payload) {
  const oldNick = payload.oldNick;
  const newNick = payload.newNick;
  const oldLower = oldNick.toLowerCase();
  const newLower = newNick.toLowerCase();

  if (payload.self) {
    rt.nick = newNick;
    addServerSystem(rt, `Ahora te llamas ${newNick}`, 'nick');
  } else {
    for (const [key, buffer] of rt.buffers) {
      if (buffer.kind !== 'channel') continue;
      const entry = buffer.users.get(oldLower);
      if (entry) {
        buffer.users.delete(oldLower);
        buffer.users.set(newLower, { nick: newNick, modes: entry.modes || '' });
        if (buffer.joined) {
          addSystem(rt, key, `${oldNick} ahora se llama ${newNick}`, 'nick');
        }
      }
    }
    const oldKey = `pm:${oldLower}`;
    const newKey = `pm:${newLower}`;
    const query = rt.buffers.get(oldKey);
    if (query) {
      rt.buffers.delete(oldKey);
      query.key = newKey;
      query.name = newNick;
      rt.buffers.set(newKey, query);
      const state = getState();
      if (state.activeServerId === rt.id && state.activeBuffers[rt.id] === oldKey) {
        updateState((st) => {
          st.activeBuffers[rt.id] = newKey;
        });
      }
    }
  }
  app.ui?.render();
}

function handleTopic(rt, payload) {
  const key = payload.channel.toLowerCase();
  const buffer = rt.buffers.get(key);
  if (!buffer) return;
  buffer.topic = payload.topic || '';
  if (!payload.silent && payload.nick) {
    addSystem(rt, key, `${payload.nick} cambió el tema a: ${payload.topic || '(vacío)'}`, 'topic');
  }
  app.ui?.render();
}

function handleNames(rt, payload) {
  const key = payload.channel.toLowerCase();
  const buffer = rt.buffers.get(key);
  if (!buffer) return;
  buffer.users = new Map();
  for (const user of payload.users || []) {
    if (!user?.nick) continue;
    buffer.users.set(user.nick.toLowerCase(), {
      nick: user.nick,
      modes: user.modes || ''
    });
  }
  app.ui?.render();
}

function handleNumeric(rt, payload) {
  const code = Number(payload.code) || 0;
  const text = payload.text || '';
  const params = payload.params || [];
  const codeLabel = String(code).padStart(3, '0');

  // Numéricos informativos que no aportan al buffer.
  const ignored = new Set([
    2, 3, 4, 5, 221, 250, 251, 252, 253, 254, 255, 265, 266,
    305, 306, 333, 372, 375, 376, 900
  ]);
  if (ignored.has(code)) return;

  if (code >= 400 || code === 263) {
    const target = params[1] ? String(params[1]).toLowerCase() : '';
    const targetBuffer = target ? rt.buffers.get(target) : null;
    if (targetBuffer) {
      addMessage(targetBuffer, {
        id: uid('m'),
        time: Date.now(),
        nick: '',
        text: `Error ${codeLabel}: ${text || 'error del servidor'}`,
        type: 'error',
        self: false,
        tags: {}
      });
      if (targetBuffer.key !== (getState().activeBuffers[rt.id] || '@server')) {
        targetBuffer.unread += 1;
      }
    } else {
      addServerSystem(rt, `Error ${codeLabel}: ${text || 'error del servidor'}`, 'error');
    }
    app.ui?.render();
  }
}

function handleIrcEvent(rt, event, payload = {}) {
  switch (event) {
    case 'status': {
      rt.status = payload.status || 'disconnected';
      rt.statusText = payload.detail || '';
      if (rt.status === 'connected') {
        addServerSystem(rt, payload.detail || 'Conectado', 'system');
      } else if (rt.status === 'disconnected') {
        addServerSystem(rt, payload.detail || 'Desconectado', 'system');
      } else if (rt.status === 'reconnecting') {
        addServerSystem(rt, payload.detail || 'Reconectando…', 'system');
      } else if (rt.status === 'error') {
        addServerSystem(rt, payload.detail || 'Error de conexión', 'error');
        app.ui?.toast(payload.detail || 'Error de conexión', 'error');
      }
      app.ui?.render();
      break;
    }
    case 'error': {
      addServerSystem(rt, payload.detail || 'Error de conexión', 'error');
      app.ui?.render();
      break;
    }
    case 'registered': {
      rt.nick = payload.nick || rt.nick;
      app.ui?.render();
      break;
    }
    case 'nickAttempt': {
      rt.statusText = `Probando apodo ${payload.nick}…`;
      app.ui?.render();
      break;
    }
    case 'message':
      handleIncomingMessage(rt, payload);
      break;
    case 'join':
      handleJoin(rt, payload);
      break;
    case 'part':
      handlePart(rt, payload);
      break;
    case 'kick':
      handleKick(rt, payload);
      break;
    case 'quit':
      handleQuit(rt, payload);
      break;
    case 'nick':
      handleNick(rt, payload);
      break;
    case 'topic':
      handleTopic(rt, payload);
      break;
    case 'names':
      handleNames(rt, payload);
      break;
    case 'numeric':
      handleNumeric(rt, payload);
      break;
    case 'sasl': {
      addServerSystem(rt, payload.text || 'Autenticación SASL correcta', 'system');
      app.ui?.render();
      break;
    }
    default:
      break;
  }
}

// ---------------------------------------------------------------------------
// Gestión de runtimes y conexiones
// ---------------------------------------------------------------------------

function connectServer(id) {
  const state = getState();
  const server = state.servers.find((item) => item.id === id);
  if (!server) return;
  let rt = runtimes.get(id);
  if (!rt) {
    rt = createRuntime(server);
    runtimes.set(id, rt);
    ensureServerBuffer(rt);
  } else {
    rt.config = { ...server };
    rt.fingerprint = connectionFingerprint(server);
  }

  if (rt.client) {
    if (rt.client.isOpen()) return;
    try {
      rt.client.disconnect('', true);
    } catch (_) {
      // ignorar
    }
  }
  ensureServerBuffer(rt);
  rt.status = 'connecting';
  rt.statusText = 'Abriendo conexión WebSocket…';
  const client = new IrcClient(server, {
    onEvent: (event, payload) => handleIrcEvent(rt, event, payload)
  });
  rt.client = client;
  addServerSystem(rt, `Conectando a ${server.host}:${server.port}…`, 'system');
  app.ui?.render();
  client.connect();
}

function disconnectServer(id) {
  const rt = runtimes.get(id);
  if (!rt) return;
  if (rt.client) {
    rt.client.disconnect('', true);
  } else {
    rt.status = 'disconnected';
    rt.statusText = '';
    app.ui?.render();
  }
}

function reconcileRuntimes() {
  if (reconciling) return;
  reconciling = true;
  try {
    const state = getState();
    const validIds = new Set(state.servers.map((server) => server.id));

    for (const [id, rt] of [...runtimes]) {
      if (!validIds.has(id)) {
        try {
          rt.client?.disconnect('', true);
        } catch (_) {
          // ignorar
        }
        runtimes.delete(id);
      }
    }

    for (const server of state.servers) {
      let rt = runtimes.get(server.id);
      if (!rt) {
        rt = createRuntime(server);
        runtimes.set(server.id, rt);
        ensureServerBuffer(rt);
        continue;
      }
      const fingerprint = connectionFingerprint(server);
      const changed = fingerprint !== rt.fingerprint;
      rt.config = { ...server };
      rt.fingerprint = fingerprint;
      const serverBuffer = rt.buffers.get('@server');
      if (serverBuffer) serverBuffer.name = server.name;

      if (changed) {
        const wasActive = ['connected', 'connecting', 'reconnecting'].includes(rt.status);
        const shouldReconnect = wasActive || (rt.status === 'error' && server.autoConnect);
        if (shouldReconnect) {
          const previous = rt.client;
          rt.client = null;
          rt.status = 'disconnected';
          rt.statusText = '';
          if (previous) {
            try {
              previous.disconnect('', true);
            } catch (_) {
              // ignorar
            }
          }
          connectServer(rt.id);
        }
      }
    }

    const firstId = state.servers[0]?.id || '';
    if (state.activeServerId && !state.servers.some((server) => server.id === state.activeServerId)) {
      updateState((st) => {
        st.activeServerId = firstId;
        if (firstId) st.activeBuffers[firstId] = st.activeBuffers[firstId] || '@server';
      });
    } else if (!state.activeServerId && firstId) {
      updateState((st) => {
        st.activeServerId = firstId;
        st.activeBuffers[firstId] = st.activeBuffers[firstId] || '@server';
      });
    }
  } finally {
    reconciling = false;
  }
}

// ---------------------------------------------------------------------------
// API pública para la interfaz
// ---------------------------------------------------------------------------

function getRuntimeForActive() {
  const state = getState();
  const serverId = state.activeServerId || state.servers[0]?.id || '';
  const rt = runtimes.get(serverId);
  const key = state.activeBuffers[serverId] || '@server';
  let buffer = null;
  if (rt && key !== '__settings__') {
    if (key === '@server') {
      ensureServerBuffer(rt);
    }
    buffer = rt.buffers.get(key) || null;
  }
  return { state, serverId, rt, key, buffer };
}

function openBuffer(serverId, key) {
  const state = getState();
  const requestedId = serverId || state.activeServerId || state.servers[0]?.id || '';
  const id = requestedId;

  if (key === '__settings__') {
    updateState((st) => {
      st.activeServerId = id;
      if (!st.activeBuffers) st.activeBuffers = {};
      st.activeBuffers[id] = '__settings__';
    });
    return;
  }

  if (!id) return;
  let rt = runtimes.get(id);
  if (!rt) {
    const server = state.servers.find((item) => item.id === id);
    if (!server) return;
    rt = createRuntime(server);
    runtimes.set(id, rt);
    ensureServerBuffer(rt);
  }
  let bufferKey = key || '@server';
  if (bufferKey === '@server') {
    ensureServerBuffer(rt);
  }
  let buffer = rt.buffers.get(bufferKey);
  if (!buffer) {
    for (const [candidateKey, candidate] of rt.buffers) {
      if (candidateKey.toLowerCase() === bufferKey.toLowerCase()) {
        buffer = candidate;
        bufferKey = candidateKey;
        break;
      }
    }
  }
  if (!buffer) return;

  buffer.unread = 0;
  buffer.mention = 0;
  updateState((st) => {
    st.activeServerId = id;
    if (!st.activeBuffers) st.activeBuffers = {};
    st.activeBuffers[id] = bufferKey;
  });
}

function getDraft() {
  const { buffer } = getRuntimeForActive();
  return buffer?.draft || '';
}

function setDraft(text) {
  const { buffer } = getRuntimeForActive();
  if (buffer) buffer.draft = String(text ?? '');
}

function echoMessage(rt, buffer, text, type = 'chat') {
  addMessage(buffer, {
    id: uid('m'),
    time: Date.now(),
    nick: rt.nick,
    text,
    type,
    self: true,
    tags: {}
  });
  buffer.draft = '';
}

function parseCommandInput(input) {
  const match = String(input).match(/^\/(\S+)(?:\s+([\s\S]*))?$/);
  if (!match) return null;
  return { cmd: match[1].toLowerCase(), rest: (match[2] || '').trim() };
}

function handleCommand(rt, buffer, input) {
  const parsed = parseCommandInput(input);
  if (!parsed) {
    app.ui?.toast('Comando inválido.', 'error');
    return false;
  }
  const { cmd, rest } = parsed;
  const client = rt.client;
  const connected = rt.status === 'connected' && client && client.isOpen();

  if (cmd === 'join') {
    if (!connected) {
      app.ui?.toast('No estás conectado al servidor.', 'error');
      return false;
    }
    if (!rest) {
      app.ui?.toast('Uso: /join #canal [clave]', 'error');
      return false;
    }
    const bits = rest.split(/\s+/);
    const channelsToken = bits[0] || '';
    const keys = bits.slice(1).join(' ');
    const channels = channelsToken
      .split(/[\s,]+/)
      .map((c) => (c.startsWith('#') || c.startsWith('&') || c.startsWith('!') || c.startsWith('+') ? c : `#${c}`))
      .filter(Boolean);
    if (!channels.length) {
      app.ui?.toast('Uso: /join #canal [clave]', 'error');
      return false;
    }
    if (!client.join(channelsToken, keys)) {
      app.ui?.toast('No se pudo enviar JOIN.', 'error');
      return false;
    }
    let firstKey = '';
    for (const channel of channels) {
      const channelBuffer = ensureChannelBuffer(rt, channel);
      if (!firstKey) firstKey = channelBuffer.key;
    }
    if (firstKey) {
      buffer.draft = '';
      openBuffer(rt.id, firstKey);
    }
    return true;
  }

  if (cmd === 'part') {
    if (!connected) {
      app.ui?.toast('No estás conectado al servidor.', 'error');
      return false;
    }
    let channel = '';
    let reason = '';
    const bits = rest.split(/\s+/).filter(Boolean);
    if (bits.length && isChannelName(bits[0])) {
      channel = bits[0];
      reason = rest.slice(rest.indexOf(bits[0]) + bits[0].length).trim();
    } else {
      channel = buffer.kind === 'channel' ? buffer.name : '';
      reason = rest;
    }
    if (!channel) {
      app.ui?.toast('Uso: /part [#canal] [motivo]', 'error');
      return false;
    }
    if (!client.part(channel, reason)) {
      app.ui?.toast('No se pudo enviar PART.', 'error');
      return false;
    }
    return true;
  }

  if (cmd === 'msg') {
    if (!connected) {
      app.ui?.toast('No estás conectado al servidor.', 'error');
      return false;
    }
    const match = rest.match(/^(\S+)(?:\s+([\s\S]*))?$/);
    if (!match) {
      app.ui?.toast('Uso: /msg usuario mensaje', 'error');
      return false;
    }
    const target = match[1];
    const message = (match[2] || '').trim();
    let targetBuffer;
    if (isChannelName(target)) {
      const key = target.toLowerCase();
      targetBuffer = rt.buffers.get(key) || ensureChannelBuffer(rt, target);
    } else {
      targetBuffer = ensureQueryBuffer(rt, target);
    }
    if (message) {
      if (!client.privmsg(target, message)) {
        app.ui?.toast('No se pudo enviar el mensaje.', 'error');
        return false;
      }
      echoMessage(rt, targetBuffer, message, 'chat');
    }
    buffer.draft = '';
    openBuffer(rt.id, targetBuffer.key);
    return true;
  }

  if (cmd === 'me') {
    if (!connected) {
      app.ui?.toast('No estás conectado al servidor.', 'error');
      return false;
    }
    if (!rest) {
      app.ui?.toast('Uso: /me acción', 'error');
      return false;
    }
    if (buffer.kind !== 'channel' && buffer.kind !== 'query') {
      app.ui?.toast('Selecciona un canal o un usuario para usar /me.', 'error');
      return false;
    }
    if (!client.privmsg(buffer.name, rest, true)) {
      app.ui?.toast('No se pudo enviar la acción.', 'error');
      return false;
    }
    echoMessage(rt, buffer, rest, 'action');
    app.ui?.render();
    return true;
  }

  if (cmd === 'nick') {
    if (!connected) {
      app.ui?.toast('No estás conectado al servidor.', 'error');
      return false;
    }
    const newNick = rest.split(/\s+/)[0];
    if (!newNick) {
      app.ui?.toast('Uso: /nick nuevo_apodo', 'error');
      return false;
    }
    if (!client.setNick(newNick)) {
      app.ui?.toast('No se pudo enviar el cambio de apodo.', 'error');
      return false;
    }
    app.ui?.toast(`Solicitando cambio de apodo a ${newNick}…`, 'info');
    return true;
  }

  if (cmd === 'topic') {
    if (!connected) {
      app.ui?.toast('No estás conectado al servidor.', 'error');
      return false;
    }
    let channel = '';
    let topic = '';
    const bits = rest.split(/\s+/).filter(Boolean);
    if (bits.length && isChannelName(bits[0])) {
      channel = bits[0];
      topic = rest.slice(rest.indexOf(bits[0]) + bits[0].length).trim();
    } else {
      channel = buffer.kind === 'channel' ? buffer.name : '';
      topic = rest;
    }
    if (!channel) {
      app.ui?.toast(rest ? 'Uso: /topic #canal nuevo tema' : 'Uso: /topic #canal [nuevo tema]', 'error');
      return false;
    }
    if (!client.setTopic(channel, topic)) {
      app.ui?.toast('No se pudo enviar TOPIC.', 'error');
      return false;
    }
    return true;
  }

  if (cmd === 'quit') {
    if (client) {
      client.disconnect(rest, true);
    } else {
      rt.status = 'disconnected';
      app.ui?.render();
    }
    return true;
  }

  if (cmd === 'clear') {
    buffer.messages = [];
    app.ui?.render();
    return true;
  }

  app.ui?.toast(`Comando no soportado: /${cmd}`, 'error');
  return false;
}

function handleSend(rawText) {
  const state = getState();
  const { serverId, rt, buffer } = getRuntimeForActive();
  if (!rt || !serverId) {
    app.ui?.toast('Agrega o selecciona un servidor primero.', 'error');
    return false;
  }
  if (!buffer) {
    app.ui?.toast('Selecciona un canal o un usuario.', 'error');
    return false;
  }
  const input = String(rawText ?? '').replace(/\r/g, '').trim();
  if (!input) return false;

  if (input.startsWith('/') && !input.startsWith('//')) {
    return handleCommand(rt, buffer, input);
  }

  const text = input.startsWith('//') ? input.slice(1) : input;
  if (buffer.kind !== 'channel' && buffer.kind !== 'query') {
    app.ui?.toast('Selecciona un canal o un mensaje privado para enviar.', 'error');
    return false;
  }
  if (rt.status !== 'connected' || !rt.client || !rt.client.isOpen()) {
    app.ui?.toast('No estás conectado al servidor. Usa ▶ para conectar.', 'error');
    return false;
  }
  if (!rt.client.privmsg(buffer.name, text)) {
    app.ui?.toast('No se pudo enviar el mensaje.', 'error');
    return false;
  }
  echoMessage(rt, buffer, text, 'chat');
  app.ui?.render();
  return true;
}

function closeBuffer(serverId, key) {
  const rt = runtimes.get(serverId);
  if (!rt) return;
  if (!key || key === '@server' || key === '__settings__') return;
  const buffer = rt.buffers.get(key);
  if (!buffer) return;
  if (buffer.kind === 'channel' && buffer.joined && rt.client && rt.client.isOpen()) {
    rt.client.part(buffer.name);
  }
  rt.buffers.delete(key);
  const state = getState();
  if (state.activeServerId === serverId && (state.activeBuffers[serverId] || '@server') === key) {
    setActiveBuffer(serverId, '@server');
  } else {
    app.ui?.render();
  }
}

function openQueryWithUser(nick) {
  const state = getState();
  const serverId = state.activeServerId || state.servers[0]?.id || '';
  if (!serverId) {
    app.ui?.toast('Agrega un servidor primero.', 'info');
    return;
  }
  let rt = runtimes.get(serverId);
  if (!rt) {
    const server = state.servers.find((item) => item.id === serverId);
    if (!server) return;
    rt = createRuntime(server);
    runtimes.set(serverId, rt);
    ensureServerBuffer(rt);
  }
  const buffer = ensureQueryBuffer(rt, nick);
  openBuffer(serverId, buffer.key);
}

function normalizeServerInput(input) {
  const base = blankServer();
  const portNumber = Number.parseInt(input.port, 10);
  return {
    ...base,
    ...input,
    id: input.id || uid('srv'),
    name: String(input.name ?? '').trim(),
    host: String(input.host ?? '').trim(),
    port: Number.isFinite(portNumber) && portNumber > 0 && portNumber <= 65535
      ? portNumber
      : base.port,
    tls: Boolean(input.tls),
    websocket: Boolean(input.websocket),
    wsUrl: String(input.wsUrl ?? '').trim(),
    nick: String(input.nick ?? '').trim() || 'Guest',
    channels: String(input.channels ?? '').trim(),
    saslUser: String(input.saslUser ?? '').trim(),
    saslPass: String(input.saslPass ?? ''),
    postCommand: String(input.postCommand ?? '').trim(),
    autoConnect: input.autoConnect === undefined ? true : Boolean(input.autoConnect)
  };
}

function addServer(input) {
  const server = normalizeServerInput({ ...input, id: input.id || uid('srv') });
  updateState((state) => {
    state.servers.push(server);
    if (!state.activeServerId) {
      state.activeServerId = server.id;
      state.activeBuffers[server.id] = '@server';
    }
  });
  if (server.autoConnect) {
    connectServer(server.id);
  }
  return server;
}

function updateServer(id, input) {
  let updated = null;
  updateState((state) => {
    const index = state.servers.findIndex((server) => server.id === id);
    if (index === -1) return;
    updated = normalizeServerInput({ ...state.servers[index], ...input, id });
    state.servers[index] = updated;
  });
  return updated;
}

function deleteServer(id) {
  updateState((state) => {
    state.servers = state.servers.filter((server) => server.id !== id);
    delete state.activeBuffers[id];
    if (state.activeServerId === id) {
      const next = state.servers[0]?.id || '';
      state.activeServerId = next;
      if (next) state.activeBuffers[next] = state.activeBuffers[next] || '@server';
    }
  });
}

function getView() {
  const state = getState();
  const summaries = state.servers.map((server) => {
    const rt = runtimes.get(server.id);
    const buffers = rt ? [...rt.buffers.values()] : [];
    const serverBuffer = buffers.find((buffer) => buffer.key === '@server');
    const sortedBuffers = buffers
      .filter((buffer) => buffer.key !== '@server')
      .sort((a, b) => {
        const rank = (buffer) => (buffer.kind === 'channel' ? 0 : 1);
        const diff = rank(a) - rank(b);
        if (diff !== 0) return diff;
        return a.name.localeCompare(b.name, 'es', { sensitivity: 'base' });
      })
      .map((buffer) => ({
        key: buffer.key,
        name: buffer.name,
        kind: buffer.kind,
        unread: buffer.unread,
        mention: buffer.mention,
        joined: buffer.joined
      }));
    return {
      id: server.id,
      name: server.name,
      host: server.host,
      port: server.port,
      nick: rt?.nick || server.nick,
      status: rt?.status || 'disconnected',
      statusText: rt?.statusText || '',
      connected: rt?.status === 'connected',
      tls: Boolean(server.tls),
      websocket: Boolean(server.websocket),
      buffers: sortedBuffers,
      unreadTotal: buffers.reduce((total, buffer) => total + (buffer.unread || 0), 0),
      serverUnread: serverBuffer?.unread || 0,
      serverMention: serverBuffer?.mention || 0
    };
  });

  const activeServerId = state.activeServerId || state.servers[0]?.id || '';
  const activeServer = summaries.find((item) => item.id === activeServerId) || null;
  const activeServerConfig = state.servers.find((item) => item.id === activeServerId) || null;
  const activeBufferKey = state.activeBuffers[activeServerId] || '@server';
  const rt = runtimes.get(activeServerId);

  let activeBuffer = null;
  if (rt && activeBufferKey !== '__settings__') {
    let buffer = rt.buffers.get(activeBufferKey);
    if (!buffer && activeBufferKey === '@server') buffer = ensureServerBuffer(rt);
    if (buffer) {
      activeBuffer = {
        key: buffer.key,
        name: buffer.name,
        kind: buffer.kind,
        topic: buffer.topic || '',
        joined: buffer.joined,
        unread: buffer.unread,
        mention: buffer.mention,
        messages: buffer.messages,
        users: [...buffer.users.values()].map((user) => ({
          nick: user.nick,
          modes: user.modes || ''
        })),
        draft: buffer.draft || ''
      };
    }
  }

  return {
    servers: summaries,
    activeServerId,
    activeServer,
    activeServerConfig,
    activeBufferKey,
    activeBuffer,
    settingsOpen: activeBufferKey === '__settings__',
    nick: rt?.nick || activeServerConfig?.nick || ''
  };
}

const app = {
  ui: null,
  getView,
  getDraft,
  setDraft,
  handleSend,
  openBuffer,
  connectServer,
  disconnectServer,
  closeBuffer,
  openQueryWithUser,
  addServer,
  updateServer,
  deleteServer
};

function registerServiceWorker() {
  if (!('serviceWorker' in navigator)) return;
  const register = () => {
    navigator.serviceWorker
      .register('./sw.js')
      .catch((error) => console.warn('IRClassic Web: Service Worker no registrado', error));
  };
  if (document.readyState === 'complete') {
    register();
  } else {
    window.addEventListener('load', register, { once: true });
  }
}

function init() {
  subscribe(() => reconcileRuntimes());
  reconcileRuntimes();
  app.ui = initUI(app);
  app.ui.render();
  for (const server of getState().servers) {
    if (server.autoConnect) {
      connectServer(server.id);
    }
  }
  registerServiceWorker();
}

if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', init, { once: true });
} else {
  init();
}
