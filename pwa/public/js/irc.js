// IRClassic Web — cliente IRC sobre WebSocket (wss://) con soporte IRCv3/SASL,
// reconexión automática y comandos básicos.

const CHANNEL_PREFIXES = '#&!+';

export function isChannelName(name) {
  return typeof name === 'string' && name.length > 0 && CHANNEL_PREFIXES.includes(name[0]);
}

export function normalizeChannelName(name) {
  const trimmed = String(name ?? '').trim();
  if (!trimmed) return '';
  return isChannelName(trimmed) ? trimmed : `#${trimmed}`;
}

export function parseChannels(value) {
  const parts = Array.isArray(value)
    ? value
    : String(value ?? '').split(/[\s,]+/);
  const result = [];
  for (const part of parts) {
    const channel = normalizeChannelName(String(part).replace(/^["']|["']$/g, ''));
    if (channel && !result.some((c) => c.toLowerCase() === channel.toLowerCase())) {
      result.push(channel);
    }
  }
  return result;
}

function sanitizeToken(value, fallback = 'irclassic') {
  const cleaned = String(value ?? '').replace(/[\s\r\n]+/g, '').replace(/^:/, '');
  return cleaned || fallback;
}

function parseTags(raw) {
  const tags = {};
  if (!raw) return tags;
  for (const pair of raw.split(';')) {
    if (!pair) continue;
    const eq = pair.indexOf('=');
    const key = eq === -1 ? pair : pair.slice(0, eq);
    let value = eq === -1 ? '' : pair.slice(eq + 1);
    value = value.replace(/\\([:s\\rn])/g, (_, ch) => {
      switch (ch) {
        case ':': return ';';
        case 's': return ' ';
        case 'r': return '\r';
        case 'n': return '\n';
        case '\\': return '\\';
        default: return ch;
      }
    });
    if (key) tags[key] = value;
  }
  return tags;
}

export function parseIrcLine(line) {
  let rest = String(line ?? '').replace(/^\uFEFF/, '');
  if (!rest) return null;

  let tags = {};
  if (rest.startsWith('@')) {
    const space = rest.indexOf(' ');
    if (space === -1) return null;
    tags = parseTags(rest.slice(1, space));
    rest = rest.slice(space + 1).replace(/^ +/, '');
  }

  let prefix = '';
  if (rest.startsWith(':')) {
    const space = rest.indexOf(' ');
    if (space === -1) return null;
    prefix = rest.slice(1, space);
    rest = rest.slice(space + 1).replace(/^ +/, '');
  }

  const space = rest.indexOf(' ');
  let command;
  let paramsPart = '';
  if (space === -1) {
    command = rest;
  } else {
    command = rest.slice(0, space);
    paramsPart = rest.slice(space + 1);
  }
  if (!command) return null;

  const params = [];
  let cursor = paramsPart.replace(/^ +/, '');
  while (cursor.length > 0) {
    if (cursor.startsWith(':')) {
      params.push(cursor.slice(1));
      break;
    }
    const nextSpace = cursor.indexOf(' ');
    if (nextSpace === -1) {
      params.push(cursor);
      break;
    }
    params.push(cursor.slice(0, nextSpace));
    cursor = cursor.slice(nextSpace + 1).replace(/^ +/, '');
  }

  const nick = prefix ? prefix.split('!')[0] : '';
  return {
    tags,
    prefix,
    nick,
    command: command.toUpperCase(),
    params,
    raw: String(line)
  };
}

function toBase64(text) {
  const bytes = new TextEncoder().encode(text);
  let binary = '';
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

function parseServerTime(tags) {
  const raw = tags && tags.time;
  if (raw) {
    const parsed = Date.parse(raw);
    if (Number.isFinite(parsed)) return parsed;
  }
  return Date.now();
}

function splitLongLine(text, maxLength = 420) {
  const chunks = [];
  let remaining = String(text);
  while (remaining.length > maxLength) {
    let cut = remaining.lastIndexOf(' ', maxLength);
    if (cut < Math.floor(maxLength / 2)) cut = maxLength;
    chunks.push(remaining.slice(0, cut));
    remaining = remaining.slice(cut).replace(/^ /, '');
  }
  if (remaining.length > 0) chunks.push(remaining);
  return chunks;
}

/**
 * Construye la URL WebSocket para un servidor.
 * - Si wsUrl existe, se usa tal cual (admitiendo {host}, {port}, {tls}
 *   para puentes WebSocket-TCP).
 * - Si websocket está activo y no hay wsUrl, deriva wss://host[:puerto]/.
 * - Si no hay forma de conectar por WebSocket devuelve null.
 */
export function buildWebSocketUrl(server) {
  const host = String(server?.host ?? '').trim();
  const port = String(server?.port ?? '').trim();
  const tls = Boolean(server?.tls);
  const raw = String(server?.wsUrl ?? '').trim();

  const fill = (template) =>
    template
      .replaceAll('{host}', encodeURIComponent(host))
      .replaceAll('{hostname}', host)
      .replaceAll('{port}', encodeURIComponent(port || (tls ? '443' : '80')))
      .replaceAll('{tls}', tls ? '1' : '0')
      .replaceAll('{secure}', tls ? 'true' : 'false');

  if (raw) {
    let url = raw.includes('{') ? fill(raw) : raw;
    if (!/^wss?:\/\//i.test(url)) url = `wss://${url}`;
    return url;
  }

  if (server?.websocket) {
    if (!host) return null;
    const effectivePort = port || (tls ? '443' : '80');
    const portPart = effectivePort === '443' || effectivePort === '80' ? '' : `:${effectivePort}`;
    return `wss://${host}${portPart}/`;
  }

  return null;
}

export class IrcClient {
  constructor(server, handlers = {}) {
    this.server = { ...server };
    this.handlers = handlers;
    this.ws = null;
    this.url = '';
    this.status = 'disconnected';
    this.manualClose = false;
    this.reconnectAttempts = 0;
    this.reconnectTimer = null;
    this.pingTimer = null;
    this.lastActivity = Date.now();
    this.registered = false;
    this.nick = sanitizeToken(server.nick, 'Guest');
    this.desiredNick = this.nick;
    this.nickAttempts = 0;
    this.joined = new Set();

    // Negociación CAP / SASL
    this.capLsDone = false;
    this.capRequested = false;
    this.capSaslOffered = false;
    this.capSaslActive = false;
    this.saslPayload = null;
    this.saslOffset = 0;

    // NAMES acumulados por canal
    this.pendingNames = new Map();

    // Fallback de subprotocolos WebSocket
    this.tryProtocols = true;
    this.protocolFallbackUsed = false;
    this.everOpened = false;
    this.recvBuffer = '';
  }

  emit(event, payload) {
    try {
      if (typeof this.handlers.onEvent === 'function') {
        this.handlers.onEvent(event, payload);
      }
    } catch (error) {
      console.error('IRClassic Web: error en handler IRC', error);
    }
  }

  setStatus(status, detail = '') {
    this.status = status;
    this.emit('status', { status, detail });
  }

  isOpen() {
    return Boolean(this.ws) && this.ws.readyState === WebSocket.OPEN;
  }

  connect() {
    this.manualClose = false;
    this.tryProtocols = true;
    this.protocolFallbackUsed = false;
    this.url = buildWebSocketUrl(this.server) || '';

    if (!this.url) {
      this.setStatus(
        'error',
        'Sin conexión WebSocket: configura una URL wss:// o activa WebSocket (los servidores IRC TCP necesitan un puente WebSocket-TCP).'
      );
      return;
    }
    if (typeof WebSocket === 'undefined') {
      this.setStatus('error', 'Este navegador no soporta WebSocket.');
      return;
    }
    if (this.ws && (this.ws.readyState === WebSocket.OPEN || this.ws.readyState === WebSocket.CONNECTING)) {
      return;
    }

    this.openSocket();
  }

  openSocket() {
    let ws;
    try {
      ws = this.tryProtocols
        ? new WebSocket(this.url, ['text.ircv3.net', 'binary.ircv3.net'])
        : new WebSocket(this.url);
      ws.binaryType = 'arraybuffer';
    } catch (error) {
      this.setStatus('error', `No se pudo abrir WebSocket: ${error?.message || error}`);
      return;
    }

    this.ws = ws;
    this.everOpened = false;
    this.recvBuffer = '';
    this.decoder = typeof TextDecoder !== 'undefined' ? new TextDecoder('utf-8') : null;

    ws.onopen = () => {
      if (this.ws !== ws) return;
      this.everOpened = true;
      this.lastActivity = Date.now();
      this.reconnectAttempts = 0;
      this.setStatus('connecting', 'Negociando conexión IRC…');
      this.startHandshake();
      this.startPingWatchdog();
    };

    ws.onmessage = (event) => {
      if (this.ws !== ws) return;
      this.lastActivity = Date.now();
      let text = '';
      if (typeof event.data === 'string') {
        text = event.data;
      } else if (event.data instanceof ArrayBuffer) {
        text = this.decoder ? this.decoder.decode(event.data) : '';
      } else if (event.data && typeof event.data.text === 'function') {
        event.data.text().then((value) => this.handleIncoming(value)).catch(() => {});
        return;
      }
      this.handleIncoming(text);
    };

    ws.onerror = () => {
      if (this.ws !== ws) return;
      if (!this.everOpened) {
        this.emit('error', { detail: 'Error de conexión WebSocket.' });
      }
    };

    ws.onclose = (event) => {
      if (this.ws !== ws) return;
      this.ws = null;
      this.stopPingWatchdog();
      this.registered = false;

      if (this.manualClose) {
        this.setStatus('disconnected', 'Desconectado');
        return;
      }

      // Algunos servidores no aceptan subprotocolos IRCv3: reintentar sin ellos.
      if (!this.everOpened && this.tryProtocols && !this.protocolFallbackUsed) {
        this.protocolFallbackUsed = true;
        this.tryProtocols = false;
        this.openSocket();
        return;
      }

      this.scheduleReconnect(event);
    };
  }

  scheduleReconnect(event) {
    this.reconnectAttempts += 1;
    const delay = Math.min(30000, 1500 * 2 ** (this.reconnectAttempts - 1));
    const seconds = Math.max(1, Math.round(delay / 1000));
    const reason = event && (event.code || event.reason)
      ? `código ${event.code}${event.reason ? `: ${event.reason}` : ''}`
      : 'conexión cerrada';
    this.setStatus(
      'reconnecting',
      `Reconectando en ${seconds}s (intento ${this.reconnectAttempts}) — ${reason}`
    );
    clearTimeout(this.reconnectTimer);
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      if (!this.manualClose) this.connect();
    }, delay);
  }

  disconnect(reason = '', manual = true) {
    this.manualClose = Boolean(manual);
    clearTimeout(this.reconnectTimer);
    this.reconnectTimer = null;
    this.stopPingWatchdog();
    const ws = this.ws;
    if (ws && ws.readyState === WebSocket.OPEN) {
      try {
        this.sendRaw(reason ? `QUIT :${reason}` : 'QUIT');
      } catch (_) {
        // ignorar
      }
      setTimeout(() => {
        try {
          ws.close(1000, reason ? String(reason).slice(0, 120) : '');
        } catch (_) {
          // ignorar
        }
      }, 120);
    } else if (ws) {
      try {
        ws.close();
      } catch (_) {
        // ignorar
      }
    }
    this.ws = null;
    this.registered = false;
    this.setStatus('disconnected', reason ? `Desconectado: ${reason}` : 'Desconectado');
  }

  startHandshake() {
    this.registered = false;
    this.capLsDone = false;
    this.capRequested = false;
    this.capSaslOffered = false;
    this.capSaslActive = false;
    this.saslPayload = null;
    this.saslOffset = 0;
    this.nick = sanitizeToken(this.server.nick, 'Guest');
    this.desiredNick = this.nick;
    this.nickAttempts = 0;
    this.joined.clear();
    this.pendingNames.clear();

    const user = sanitizeToken(this.server.nick, 'Guest');
    this.sendRaw('CAP LS 302');
    this.sendRaw(`NICK ${this.nick}`);
    this.sendRaw(`USER ${user} 0 * :${user}`);
  }

  startPingWatchdog() {
    this.stopPingWatchdog();
    this.pingTimer = setInterval(() => {
      const ws = this.ws;
      if (!ws || ws.readyState !== WebSocket.OPEN) return;
      if (Date.now() - this.lastActivity > 150000) {
        try {
          ws.close();
        } catch (_) {
          // ignorar
        }
        return;
      }
      try {
        this.sendRaw('PING :irclassic');
      } catch (_) {
        // ignorar
      }
    }, 60000);
  }

  stopPingWatchdog() {
    if (this.pingTimer) {
      clearInterval(this.pingTimer);
      this.pingTimer = null;
    }
  }

  sendRaw(line) {
    const ws = this.ws;
    if (!ws || ws.readyState !== WebSocket.OPEN) return false;
    const safeLine = String(line).replace(/[\r\n]+/g, ' ');
    ws.send(`${safeLine}\r\n`);
    return true;
  }

  handleIncoming(text) {
    if (!text) return;
    const combined = (this.recvBuffer || '') + text;
    const parts = combined.split(/\r?\n/);
    const remainder = parts.pop() ?? '';
    for (const line of parts) {
      this.processLine(line);
    }
    // En IRCv3 WebSocket cada frame suele ser un mensaje completo sin CRLF.
    if (remainder.trim()) {
      this.processLine(remainder);
    }
    this.recvBuffer = '';
  }

  processLine(line) {
    if (!line || !line.trim()) return;
    const parsed = parseIrcLine(line);
    if (!parsed) return;
    this.emit('raw', parsed);
    try {
      this.handleParsed(parsed);
    } catch (error) {
      console.error('IRClassic Web: error procesando línea IRC', line, error);
    }
  }

  handleParsed(msg) {
    const { command, params, tags, nick } = msg;

    if (command === 'PING') {
      const token = params[0] ?? params[params.length - 1] ?? 'irclassic';
      this.sendRaw(`PONG :${token}`);
      return;
    }
    if (command === 'PONG') {
      this.lastActivity = Date.now();
      return;
    }
    if (command === 'CAP') {
      this.handleCap(msg);
      return;
    }
    if (command === 'AUTHENTICATE') {
      this.handleAuthenticate(msg);
      return;
    }
    if (command === '900' || command === '903' || command === '904' || command === '905' || command === '906' || command === '907') {
      this.handleSaslResult(msg);
      return;
    }
    if (command === '001') {
      this.registered = true;
      this.nick = params[0] || this.desiredNick || this.nick;
      this.desiredNick = this.nick;
      this.reconnectAttempts = 0;
      this.setStatus('connected', `Conectado como ${this.nick}`);
      this.emit('registered', { nick: this.nick });
      this.runPostCommand();
      const channels = parseChannels(this.server.channels);
      if (channels.length) this.join(channels);
      return;
    }
    if (command === '433') {
      if (!this.registered && this.nickAttempts < 4) {
        this.nickAttempts += 1;
        const base = this.desiredNick.slice(0, 26);
        const nextNick = `${base}_`.slice(0, 30);
        this.desiredNick = nextNick;
        this.emit('nickAttempt', { nick: nextNick });
        this.sendRaw(`NICK ${nextNick}`);
        return;
      }
      this.emit('numeric', { code: 433, params, nick, text: params[params.length - 1] || 'Nick en uso' });
      return;
    }
    if (command === 'NICK') {
      const oldNick = nick;
      const newNick = params[0] || '';
      if (!newNick) return;
      const self = oldNick.toLowerCase() === this.nick.toLowerCase();
      if (self) {
        this.nick = newNick;
        this.desiredNick = newNick;
      }
      this.emit('nick', { oldNick, newNick, self });
      return;
    }
    if (command === 'JOIN') {
      const channel = params[0] || '';
      if (!channel) return;
      const self = nick.toLowerCase() === this.nick.toLowerCase();
      if (self) this.joined.add(channel.toLowerCase());
      this.emit('join', { channel, nick, self });
      return;
    }
    if (command === 'PART') {
      const channel = params[0] || '';
      const reason = params[1] || '';
      if (!channel) return;
      const self = nick.toLowerCase() === this.nick.toLowerCase();
      if (self) this.joined.delete(channel.toLowerCase());
      this.emit('part', { channel, nick, reason, self });
      return;
    }
    if (command === 'KICK') {
      const channel = params[0] || '';
      const victim = params[1] || '';
      const reason = params[2] || '';
      if (!channel || !victim) return;
      const self = victim.toLowerCase() === this.nick.toLowerCase();
      if (self) this.joined.delete(channel.toLowerCase());
      this.emit('kick', { channel, nick, victim, reason, self });
      return;
    }
    if (command === 'QUIT') {
      const reason = params[0] || '';
      const self = nick.toLowerCase() === this.nick.toLowerCase();
      if (self) this.joined.clear();
      this.emit('quit', { nick, reason, self });
      return;
    }
    if (command === 'TOPIC') {
      const channel = params[0] || '';
      const topic = params[1] ?? '';
      if (!channel) return;
      this.emit('topic', { channel, topic, nick });
      return;
    }
    if (command === 'PRIVMSG' || command === 'NOTICE') {
      this.handlePrivateMessage(msg);
      return;
    }
    if (command === '353') {
      const channel = params[2] || '';
      const namesRaw = params[3] || '';
      if (!channel) return;
      const key = channel.toLowerCase();
      const list = this.pendingNames.get(key) || [];
      for (const token of namesRaw.split(/\s+/).filter(Boolean)) {
        let i = 0;
        let modes = '';
        while (i < token.length && '~&@%+'.includes(token[i])) {
          modes += token[i];
          i += 1;
        }
        const userName = token.slice(i);
        if (userName) list.push({ nick: userName, modes: [...new Set(modes.split(''))].join('') });
      }
      this.pendingNames.set(key, list);
      return;
    }
    if (command === '366') {
      const channel = params[1] || '';
      if (!channel) return;
      const key = channel.toLowerCase();
      const list = this.pendingNames.get(key) || [];
      this.pendingNames.delete(key);
      this.emit('names', { channel, users: list });
      return;
    }
    if (command === '332') {
      const channel = params[1] || '';
      const topic = params[2] ?? '';
      if (channel) this.emit('topic', { channel, topic, nick: '', silent: true });
      return;
    }
    if (command === '331') {
      const channel = params[1] || '';
      if (channel) this.emit('topic', { channel, topic: '', nick: '', silent: true });
      return;
    }
    if (/^\d{3}$/.test(command)) {
      this.emit('numeric', { code: Number(command), params, nick, text: params[params.length - 1] || '' });
    }
  }

  handleCap(msg) {
    const { params } = msg;
    const sub = String(params[1] || '').toUpperCase();
    const capsText = params[params.length - 1] || '';
    const more = params.length >= 4 && params[2] === '*';

    if (sub === 'LS') {
      const offersSasl = /(^|\s)sasl(=\S+)?(\s|$)/i.test(capsText);
      const hasCreds = Boolean(this.server.saslUser && this.server.saslPass);
      if (offersSasl && hasCreds && !this.capRequested) {
        this.capRequested = true;
        this.capSaslOffered = true;
        this.sendRaw('CAP REQ :sasl');
      }
      if (!more) {
        this.capLsDone = true;
        if (!this.capRequested) this.sendRaw('CAP END');
      }
      return;
    }

    if (sub === 'ACK') {
      if (/\bsasl\b/i.test(capsText) && this.capSaslOffered && !this.capSaslActive) {
        this.capSaslActive = true;
        this.saslPayload = null;
        this.saslOffset = 0;
        this.sendRaw('AUTHENTICATE PLAIN');
      }
      return;
    }

    if (sub === 'NAK') {
      if (this.capRequested) {
        this.capRequested = false;
        this.capSaslOffered = false;
        this.capSaslActive = false;
        this.emit('error', { detail: 'El servidor rechazó la negociación SASL; continuando sin autenticación.' });
        this.sendRaw('CAP END');
      }
      return;
    }
  }

  handleAuthenticate(msg) {
    if (!this.capSaslActive) return;
    const param = msg.params[0] || '';
    if (param !== '+') return;
    if (!this.server.saslUser || !this.server.saslPass) {
      this.sendRaw('AUTHENTICATE *');
      return;
    }
    if (this.saslPayload === null) {
      this.saslPayload = toBase64(`\0${this.server.saslUser}\0${this.server.saslPass}`);
      this.saslOffset = 0;
    }
    if (this.saslOffset < this.saslPayload.length) {
      const chunk = this.saslPayload.slice(this.saslOffset, this.saslOffset + 400);
      this.saslOffset += chunk.length;
      this.sendRaw(`AUTHENTICATE ${chunk}`);
    } else {
      // El bloque anterior medía exactamente 400 bytes: confirmar fin.
      this.sendRaw('AUTHENTICATE +');
    }
  }

  handleSaslResult(msg) {
    const code = Number(msg.command);
    const text = msg.params[msg.params.length - 1] || '';
    if (code === 900) {
      this.emit('numeric', { code, params: msg.params, nick: msg.nick, text });
      return;
    }
    if (code === 903) {
      this.capSaslActive = false;
      this.capRequested = false;
      this.sendRaw('CAP END');
      this.emit('sasl', { ok: true, text: text || 'Autenticación SASL correcta' });
      return;
    }
    // 904, 905, 906, 907
    this.capSaslActive = false;
    this.capRequested = false;
    this.sendRaw('CAP END');
    this.emit('numeric', {
      code,
      params: msg.params,
      nick: msg.nick,
      text: text || `Autenticación SASL fallida (${code})`
    });
  }

  handlePrivateMessage(msg) {
    const { command, params, tags, nick } = msg;
    const target = params[0] || '';
    let text = params[1] ?? '';
    if (!target) return;

    let type = command === 'NOTICE' ? 'notice' : 'chat';

    if (text.startsWith('\x01')) {
      const inner = text.endsWith('\x01') ? text.slice(1, -1) : text.slice(1);
      const upper = inner.toUpperCase();
      if (upper.startsWith('ACTION')) {
        type = command === 'NOTICE' ? 'notice' : 'action';
        text = inner.replace(/^ACTION\s?/i, '');
      } else if (upper.startsWith('VERSION')) {
        this.sendRaw(`NOTICE ${nick} :\x01VERSION IRClassic Web\x01`);
        return;
      } else if (upper.startsWith('PING')) {
        this.sendRaw(`NOTICE ${nick} :\x01${inner}\x01`);
        return;
      } else {
        // Otros CTCP no se muestran como mensajes normales.
        return;
      }
    }

    this.emit('message', {
      command,
      type,
      target,
      nick,
      text,
      tags: tags || {},
      time: parseServerTime(tags),
      isChannel: isChannelName(target)
    });
  }

  runPostCommand() {
    const raw = String(this.server.postCommand ?? '').trim();
    if (!raw) return;
    for (const line of raw.split(/\r?\n/)) {
      const entry = line.trim();
      if (!entry) continue;
      this.executeSimpleCommand(entry);
    }
  }

  executeSimpleCommand(input) {
    const value = String(input ?? '').trim();
    if (!value) return;
    if (!value.startsWith('/')) {
      this.sendRaw(value);
      return;
    }
    const match = value.match(/^\/(\S+)(?:\s+([\s\S]*))?$/);
    if (!match) return;
    const command = match[1].toLowerCase();
    const rest = (match[2] || '').trim();
    switch (command) {
      case 'join':
        this.join(rest);
        break;
      case 'part': {
        const bits = rest.split(/\s+/);
        this.part(bits[0] || '', bits.slice(1).join(' '));
        break;
      }
      case 'msg': {
        const [target, ...words] = rest.split(/\s+/);
        if (target && words.length) this.privmsg(target, words.join(' '));
        break;
      }
      case 'nick':
        if (rest) this.setNick(rest.split(/\s+/)[0]);
        break;
      case 'topic': {
        const [channel, ...words] = rest.split(/\s+/);
        if (channel) this.setTopic(channel, words.join(' '));
        break;
      }
      case 'quit':
        this.disconnect(rest, true);
        break;
      case 'raw':
        this.sendRaw(rest);
        break;
      default:
        this.sendRaw(value.slice(1));
        break;
    }
  }

  join(channelsInput, keys = '') {
    const channels = parseChannels(channelsInput);
    if (!channels.length) return false;
    const keyPart = String(keys ?? '').trim();
    return this.sendRaw(`JOIN ${channels.join(',')}${keyPart ? ` ${keyPart}` : ''}`);
  }

  part(channel, reason = '') {
    const name = normalizeChannelName(channel);
    if (!name) return false;
    return this.sendRaw(reason ? `PART ${name} :${reason}` : `PART ${name}`);
  }

  privmsg(target, text, action = false) {
    const destination = String(target ?? '').trim();
    const content = String(text ?? '').replace(/\r/g, '');
    if (!destination || !content.trim()) return false;
    const lines = content.split('\n');
    let sent = false;
    for (const rawLine of lines) {
      const line = rawLine.trimEnd();
      if (!line) continue;
      for (const chunk of splitLongLine(line)) {
        const payload = action ? `\x01ACTION ${chunk}\x01` : chunk;
        sent = this.sendRaw(`PRIVMSG ${destination} :${payload}`) || sent;
      }
    }
    return sent;
  }

  notice(target, text) {
    const destination = String(target ?? '').trim();
    const content = String(text ?? '').replace(/\r?\n/g, ' ').trim();
    if (!destination || !content) return false;
    return this.sendRaw(`NOTICE ${destination} :${content}`);
  }

  setNick(nick) {
    const desired = sanitizeToken(nick, '');
    if (!desired) return false;
    this.desiredNick = desired;
    return this.sendRaw(`NICK ${desired}`);
  }

  setTopic(channel, topic = '') {
    const name = normalizeChannelName(channel);
    if (!name) return false;
    const value = String(topic ?? '').trim();
    return this.sendRaw(value ? `TOPIC ${name} :${value}` : `TOPIC ${name}`);
  }
}
