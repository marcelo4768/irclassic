// IRClassic Web — interfaz reactiva: zonas (chat inmutable, servidores, usuarios,
// panel de emojis e inbox), vista de configuración integrada, temas en vivo y móvil.

import {
  getState,
  updateState,
  saveState,
  subscribe,
  THEME_PRESETS,
  FONT_PRESETS,
  aiReady,
  blankServer
} from './state.js';
import {
  EMOJI_CATEGORIES,
  searchEmojis,
  pushRecent,
  uploadFile,
  translateText,
  notificationPermission,
  requestNotificationPermission,
  showNotification
} from './addons.js';

let app = null;
const els = {};

const ui = {
  mobileView: 'chat',
  serverFilter: '',
  userFilter: '',
  emojiCategory: 'recent',
  emojiQuery: '',
  settingsTab: 'zones',
  settingsQuery: '',
  serverDraft: null,
  returnBuffer: null,
  resetSettingsScroll: false,
  lastBufferRef: '',
  lastMessagesKey: '',
  autoScroll: true,
  uploadBusy: false,
  translatingInput: false,
  topicExpanded: false,
  topicBufferKey: '',
  historyIndex: -1,
  initialized: false
};

const $ = (id) => document.getElementById(id);
const emojiWinkTimers = new WeakMap();
const CLEARABLE_FIELD_SELECTOR = '#message-input, #servers-filter, #users-filter, #emoji-search, #settings-search';

const ESCAPE_MAP = {
  '&': '&amp;',
  '<': '&lt;',
  '>': '&gt;',
  '"': '&quot;',
  "'": '&#39;'
};

function esc(value) {
  return String(value ?? '').replace(/[&<>"']/g, (ch) => ESCAPE_MAP[ch]);
}

function isMobileViewport() {
  return window.matchMedia('(max-width: 820px)').matches;
}

function formatTime(timestamp) {
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleTimeString('es', { hour: '2-digit', minute: '2-digit', hour12: false });
}

function renderMessageBody(text) {
  const raw = String(text ?? '');
  const urlPattern = /https?:\/\/[^\s<>"']+/g;
  let result = '';
  let lastIndex = 0;
  for (const match of raw.matchAll(urlPattern)) {
    const url = match[0];
    const index = match.index ?? 0;
    result += esc(raw.slice(lastIndex, index));
    const parts = url.match(/^(.*?)([),.;!?]*)$/);
    const clean = parts ? parts[1] : url;
    const trailing = parts ? parts[2] : '';
    result += `<a href="${esc(clean)}" target="_blank" rel="noopener noreferrer">${esc(clean)}</a>${esc(trailing)}`;
    lastIndex = index + url.length;
  }
  result += esc(raw.slice(lastIndex));
  return result;
}

function isMentionText(text, nick) {
  if (!nick) return false;
  const escaped = String(nick).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  try {
    const pattern = new RegExp(`(^|[^A-Za-z0-9_\\-\\[\\]\\\\\`^{}|])${escaped}([^A-Za-z0-9_\\-\\[\\]\\\\\`^{}|]|$)`, 'i');
    return pattern.test(text);
  } catch (_) {
    return String(text).toLowerCase().includes(String(nick).toLowerCase());
  }
}

// ---------------------------------------------------------------------------
// Tema
// ---------------------------------------------------------------------------

function hexLuminance(hex) {
  const clean = String(hex || '').replace('#', '');
  if (clean.length !== 6) return 0;
  const channels = [0, 2, 4].map((index) => {
    const value = Number.parseInt(clean.slice(index, index + 2), 16) / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
}

function nickColor(nick, isLightBg) {
  const key = String(nick || '').toLowerCase();
  let hash = 0;
  for (let i = 0; i < key.length; i += 1) {
    hash = (hash * 31 + key.charCodeAt(i)) >>> 0;
  }
  const hue = hash % 360;
  const saturation = 72;
  const lightness = isLightBg ? 34 : 68;
  return `hsl(${hue}, ${saturation}%, ${lightness}%)`;
}

export function applyTheme(state = getState()) {
  const colors = state.theme?.colors || THEME_PRESETS['IRClassic Dark'];
  const root = document.documentElement;
  const variables = {
    background: '--bg',
    bubble: '--bubble',
    border: '--border',
    accent: '--accent',
    text: '--text',
    mention: '--mention'
  };
  for (const [key, cssVar] of Object.entries(variables)) {
    if (colors[key]) root.style.setProperty(cssVar, colors[key]);
  }
  const accent = colors.accent || '#a68c44';
  root.style.setProperty('--accent-contrast', hexLuminance(accent) > 0.5 ? '#141217' : '#ffffff');
  const fontPreset = FONT_PRESETS[state.theme?.fontFamily] || FONT_PRESETS.system;
  root.style.setProperty('--active-font', fontPreset.stack);
  root.style.setProperty('--base-font-size', (state.theme.fontSize || 17) + 'px');
  root.style.setProperty('--emoji-size', (state.settings.emojiSize || 50) + 'px');
  root.style.colorScheme = hexLuminance(colors.background || '#151417') > 0.55 ? 'light' : 'dark';
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) meta.setAttribute('content', accent);
}

// ---------------------------------------------------------------------------
// Toasts
// ---------------------------------------------------------------------------

function toast(message, type = 'info') {
  if (!els.toastContainer) return;
  const node = document.createElement('div');
  node.className = `toast toast-${type}`;
  node.textContent = String(message ?? '');
  els.toastContainer.appendChild(node);
  while (els.toastContainer.children.length > 4) {
    els.toastContainer.firstElementChild?.remove();
  }
  setTimeout(() => {
    node.classList.add('toast-hide');
    setTimeout(() => node.remove(), 260);
  }, 4200);
}

// ---------------------------------------------------------------------------
// Entrada de texto e inbox
// ---------------------------------------------------------------------------

function autoResizeInput() {
  const ta = els.messageInput;
  if (!ta) return;
  ta.style.height = 'auto';
  const next = Math.min(Math.max(ta.scrollHeight || 44, 44), 132);
  ta.style.height = `${next}px`;
}

function updateInboxMode() {
  if (!els.messageInput) return;
  const empty = els.messageInput.value.trim().length === 0;
  els.actionsEmpty.classList.toggle('hidden', !empty);
  els.actionsTyping.classList.toggle('hidden', empty);
  const aiOn = aiReady(getState().ai);
  els.aiBtn.classList.toggle('hidden', !aiOn);
  els.aiBtn.disabled = ui.translatingInput;
  els.aiBtn.textContent = ui.translatingInput ? '…' : 'EN';
  els.aiBtn.title = 'Traducir al inglés y enviar (Send-EN)';
  els.sendBtn.disabled = empty;
  if (els.uploadBtn) els.uploadBtn.disabled = ui.uploadBusy;
  if (els.uploadProgress) {
    els.uploadProgress.classList.toggle('hidden', !ui.uploadBusy);
    if (!ui.uploadBusy) els.uploadProgress.textContent = '';
  }
  const emojiOpen = isEmojiZoneVisible();
  document.querySelectorAll('.inbox [data-action="emoji"]').forEach((btn) => {
    btn.classList.toggle('active', emojiOpen);
    btn.setAttribute('aria-expanded', emojiOpen ? 'true' : 'false');
  });
}

function handleInputChanged() {
  ui.historyIndex = -1;
  autoResizeInput();
  app.setDraft(els.messageInput.value);
  updateInboxMode();
}

function clearTextBox(input) {
  if (!input || input.value === '') return;
  input.value = '';
  if (input === els.messageInput) {
    handleInputChanged();
  } else {
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }
}

function recordSentMessage(rawText) {
  ui.historyIndex = -1;
  const value = String(rawText ?? '');
  if (!value.trim()) return;
  updateState((state) => {
    const history = Array.isArray(state.sentHistory) ? state.sentHistory : [];
    if (history[history.length - 1] !== value) {
      history.push(value);
    }
    state.sentHistory = history.slice(-20);
  }, { silent: true });
}

function navigateInboxHistory(direction) {
  const list = getState().sentHistory || [];
  const input = els.messageInput;
  if (!input) return;

  const applyValue = (value) => {
    input.value = value;
    try {
      input.setSelectionRange(value.length, value.length);
    } catch (_) {
      // ignorar
    }
    autoResizeInput();
    app.setDraft(value);
    updateInboxMode();
  };

  if (direction === -1) {
    if (!list.length) return;
    if (ui.historyIndex === -1) {
      ui.historyIndex = list.length - 1;
    } else if (ui.historyIndex > 0) {
      ui.historyIndex -= 1;
    }
    applyValue(list[ui.historyIndex] ?? '');
    return;
  }

  if (direction === 1) {
    if (ui.historyIndex >= 0) {
      if (ui.historyIndex < list.length - 1) {
        ui.historyIndex += 1;
        applyValue(list[ui.historyIndex] ?? '');
      } else {
        ui.historyIndex = -1;
        clearTextBox(input);
      }
    } else if (input.value !== '') {
      clearTextBox(input);
    }
  }
}

function insertIntoInput(text) {
  const ta = els.messageInput;
  const start = ta.selectionStart ?? ta.value.length;
  const end = ta.selectionEnd ?? ta.value.length;
  const before = ta.value.slice(0, start);
  const after = ta.value.slice(end);
  ta.value = before + text + after;
  const position = start + text.length;
  try {
    ta.setSelectionRange(position, position);
  } catch (_) {
    // ignorar
  }
  ta.focus();
  handleInputChanged();
}

function submitInput() {
  const value = els.messageInput.value;
  if (!value.trim()) return;
  const ok = app.handleSend(value);
  if (!ok) return;
  recordSentMessage(value);
  els.messageInput.value = '';
  app.setDraft('');
  autoResizeInput();
  updateInboxMode();
  ui.autoScroll = true;
  if (
    getState().settings.inbox.visibility === 'auto' ||
    getState().settings.emojiZone.visibility === 'auto'
  ) {
    updateState((state) => {
      if (state.settings.inbox.visibility === 'auto') state.settings.inbox.open = false;
      if (state.settings.emojiZone.visibility === 'auto') state.settings.emojiZone.open = false;
    });
  }
}

async function translateAndSend() {
  const ai = getState().ai;
  if (!aiReady(ai)) {
    toast('Completa URL, Model y API Key de IA en Configuración.', 'info');
    return;
  }
  const text = els.messageInput.value.trim();
  if (!text || ui.translatingInput) return;
  const before = app.getView();
  const beforeKey = `${before.activeServerId}|${before.activeBufferKey}`;
  ui.translatingInput = true;
  updateInboxMode();
  try {
    const translated = await translateText(text, ai, { from: 'es', to: 'en' });
    const current = app.getView();
    if (`${current.activeServerId}|${current.activeBufferKey}` !== beforeKey) {
      toast('Cambiaste de conversación durante la traducción; no se envió el mensaje.', 'info');
      return;
    }
    const ok = app.handleSend(translated);
    if (ok) {
      recordSentMessage(text);
      els.messageInput.value = '';
      app.setDraft('');
      autoResizeInput();
      ui.autoScroll = true;
      toast('Mensaje traducido al inglés y enviado.', 'success');
      if (
        getState().settings.inbox.visibility === 'auto' ||
        getState().settings.emojiZone.visibility === 'auto'
      ) {
        updateState((state) => {
          if (state.settings.inbox.visibility === 'auto') state.settings.inbox.open = false;
          if (state.settings.emojiZone.visibility === 'auto') state.settings.emojiZone.open = false;
        });
      }
    }
  } catch (error) {
    toast(`No se pudo traducir: ${error?.message || error}`, 'error');
  } finally {
    ui.translatingInput = false;
    updateInboxMode();
  }
}

async function handleFilesUpload(files) {
  const list = Array.from(files || []).filter(Boolean);
  if (!list.length) return;
  if (ui.uploadBusy) {
    toast('Ya hay una subida en curso.', 'info');
    return;
  }
  ui.uploadBusy = true;
  updateInboxMode();
  try {
    for (const file of list) {
      const name = file.name || 'archivo';
      els.uploadProgress.textContent = `Subiendo ${name}…`;
      els.uploadProgress.classList.remove('hidden');
      try {
        const url = await uploadFile(file, getState().upload);
        const needsSpace = els.messageInput.value.length > 0 && !/\s$/.test(els.messageInput.value);
        insertIntoInput(`${needsSpace ? ' ' : ''}${url} `);
        toast(`Archivo subido: ${url}`, 'success');
      } catch (error) {
        toast(`Error al subir archivo: ${error?.message || error}`, 'error');
      }
    }
  } finally {
    ui.uploadBusy = false;
    updateInboxMode();
  }
}

// ---------------------------------------------------------------------------
// Emojis
// ---------------------------------------------------------------------------

function isEmojiZoneVisible() {
  if (isMobileViewport()) return ui.mobileView === 'emoji';
  return Boolean(getState().settings.emojiZone?.open);
}

function renderEmojiGrid() {
  const grid = els.emojiGrid || $('emoji-grid');
  if (!grid) return;
  const recent = getState().recentEmojis || [];
  const list = searchEmojis(ui.emojiQuery, ui.emojiCategory, recent);
  if (!list.length) {
    grid.innerHTML = `<p class="emoji-empty">${
      ui.emojiQuery.trim()
        ? 'No se encontraron emojis.'
        : 'Aún no hay emojis recientes. Elige uno de las categorías.'
    }</p>`;
    return;
  }
  grid.innerHTML = list
    .map(
      (item) =>
        `<button type="button" class="emoji-btn" data-emoji="${esc(item.e)}" title="${esc(item.n)}" aria-label="${esc(item.n)}">${item.e}</button>`
    )
    .join('');
}

function renderEmojiCats() {
  const cats = els.emojiCats || $('emoji-cats');
  if (!cats) return;
  cats.innerHTML = EMOJI_CATEGORIES.map(
    (cat) =>
      `<button type="button" class="emoji-cat ${cat.id === ui.emojiCategory ? 'active' : ''}" data-emoji-cat="${cat.id}" title="${esc(cat.label)}" aria-label="${esc(cat.label)}" role="tab" aria-selected="${cat.id === ui.emojiCategory ? 'true' : 'false'}"><span aria-hidden="true">${cat.icon}</span></button>`
  ).join('');
}

function resetEmojiToRecent() {
  ui.emojiCategory = 'recent';
  ui.emojiQuery = '';
  const search = els.emojiSearch || $('emoji-search');
  if (search) search.value = '';
}

function toggleEmojiPicker(button) {
  const emojiButtons = document.querySelectorAll('.inbox [data-action="emoji"]');
  const target = button instanceof Element ? button : emojiButtons[0];
  if (target) {
    target.textContent = '😉';
    const previousTimer = emojiWinkTimers.get(target);
    if (previousTimer) clearTimeout(previousTimer);
    const timer = setTimeout(() => {
      emojiWinkTimers.delete(target);
      if (target.dataset.emojiHover !== '1') {
        target.textContent = '😊';
      }
    }, 280);
    emojiWinkTimers.set(target, timer);
  }

  if (isMobileViewport()) {
    const open = ui.mobileView !== 'emoji';
    ui.mobileView = open ? 'emoji' : 'chat';
    updateState((state) => {
      state.settings.emojiZone.open = open;
      if (open) state.settings.inbox.open = true;
    });
    if (open) {
      resetEmojiToRecent();
      renderEmojiCats();
      renderEmojiGrid();
    }
    return;
  }
  let opening = false;
  updateState((state) => {
    const zone = state.settings.emojiZone;
    zone.open = !zone.open;
    opening = zone.open;
    if (zone.open) closeSameSideZones(state, 'emojiZone');
  });
  if (opening) {
    resetEmojiToRecent();
    renderEmojiCats();
    renderEmojiGrid();
  }
}

function closeEmojiPicker() {
  const state = getState();
  const leavingMobileEmoji = isMobileViewport() && ui.mobileView === 'emoji';
  if (!state.settings.emojiZone.open && !leavingMobileEmoji) return;
  if (leavingMobileEmoji) ui.mobileView = 'chat';
  updateState((st) => {
    st.settings.emojiZone.open = false;
  });
}

function pickEmoji(emoji) {
  if (!emoji) return;
  insertIntoInput(emoji);
  updateState((state) => {
    state.recentEmojis = pushRecent(state.recentEmojis, emoji);
  }, { silent: true });
  if (ui.emojiCategory === 'recent') renderEmojiGrid();
  if (getState().settings.emojiZone.visibility === 'auto') {
    const toChat = isMobileViewport();
    if (toChat) ui.mobileView = 'chat';
    updateState((state) => {
      state.settings.emojiZone.open = false;
      if (toChat) state.settings.inbox.open = true;
    });
  }
}

// ---------------------------------------------------------------------------
// Traducción de mensajes recibidos
// ---------------------------------------------------------------------------

async function translateMessage(msgId) {
  const ai = getState().ai;
  if (!aiReady(ai)) return;
  const view = app.getView();
  const buffer = view.activeBuffer;
  if (!buffer) return;
  const message = buffer.messages.find((item) => item.id === msgId);
  if (!message || message.translating) return;
  message.translating = true;
  render();
  try {
    const translated = await translateText(message.text, ai, { auto: true });
    message.translated = translated;
  } catch (error) {
    toast(`No se pudo traducir el mensaje: ${error?.message || error}`, 'error');
  } finally {
    message.translating = false;
    render();
  }
}

// ---------------------------------------------------------------------------
// Zonas, móvil e intercambio de lados
// ---------------------------------------------------------------------------

const SIDE_ZONE_KEYS = ['serversZone', 'usersZone', 'emojiZone'];

function closeSameSideZones(state, targetKey) {
  const target = state.settings[targetKey];
  if (!target || !target.open) return;
  for (const key of SIDE_ZONE_KEYS) {
    if (key === targetKey) continue;
    const panel = state.settings[key];
    if (panel && panel.open && panel.side === target.side) {
      panel.open = false;
    }
  }
}

function setMobileView(view) {
  if (!['servers', 'chat', 'users', 'emoji'].includes(view)) return;
  ui.mobileView = view;
  const emojiOpen = view === 'emoji';
  if (emojiOpen) {
    resetEmojiToRecent();
    renderEmojiCats();
    renderEmojiGrid();
  }
  if (getState().settings.emojiZone.open !== emojiOpen) {
    updateState((st) => {
      st.settings.emojiZone.open = emojiOpen;
    });
    return;
  }
  render();
}

function autoHideZone(zoneKey) {
  const state = getState();
  const zone = state.settings[zoneKey];
  if (zone && zone.visibility === 'auto' && zone.open) {
    updateState((st) => {
      st.settings[zoneKey].open = false;
    });
  }
}

function toggleServers() {
  if (isMobileViewport()) {
    setMobileView(ui.mobileView === 'servers' ? 'chat' : 'servers');
    return;
  }
  updateState((state) => {
    const zone = state.settings.serversZone;
    zone.open = !zone.open;
    if (zone.open) closeSameSideZones(state, 'serversZone');
  });
}

function toggleUsers() {
  if (isMobileViewport()) {
    setMobileView(ui.mobileView === 'users' ? 'chat' : 'users');
    return;
  }
  updateState((state) => {
    const zone = state.settings.usersZone;
    zone.open = !zone.open;
    if (zone.open) closeSameSideZones(state, 'usersZone');
  });
}

function toggleInbox() {
  if (isMobileViewport() && ui.mobileView !== 'chat') {
    ui.mobileView = 'chat';
    updateState((state) => {
      state.settings.inbox.open = true;
      state.settings.emojiZone.open = false;
    });
    return;
  }
  updateState((state) => {
    state.settings.inbox.open = !state.settings.inbox.open;
  });
}

function swapSides() {
  const flip = (side) => (side === 'left' ? 'right' : 'left');
  updateState((state) => {
    state.settings.serversZone.side = flip(state.settings.serversZone.side);
    state.settings.usersZone.side = flip(state.settings.usersZone.side);
    state.settings.inbox.side = flip(state.settings.inbox.side);
    if (state.settings.emojiZone) {
      state.settings.emojiZone.side = flip(state.settings.emojiZone.side);
    }
  });
}

// ---------------------------------------------------------------------------
// Configuración integrada
// ---------------------------------------------------------------------------

function openSettings(tab = 'zones', serverDraft) {
  const state = getState();
  if (typeof tab === 'string' && tab) ui.settingsTab = tab;
  if (serverDraft !== undefined) ui.serverDraft = serverDraft;
  const activeId = state.activeServerId || '';
  const currentKey = activeId ? state.activeBuffers[activeId] || '' : '';
  if (currentKey !== '__settings__') {
    ui.returnBuffer = { serverId: activeId, key: currentKey };
  }
  ui.mobileView = 'chat';
  ui.resetSettingsScroll = true;
  ui.settingsTab = ui.settingsTab || 'zones';
  const targetId = activeId || state.servers[0]?.id || '';
  app.openBuffer(targetId, '__settings__');
}

function closeSettings() {
  const returnTo = ui.returnBuffer;
  ui.returnBuffer = null;
  if (
    returnTo &&
    returnTo.serverId &&
    returnTo.key &&
    returnTo.key !== '__settings__' &&
    app.openBuffer(returnTo.serverId, returnTo.key)
  ) {
    return;
  }
  updateState((st) => {
    st.activeServerId = '';
    if (!st.activeBuffers) st.activeBuffers = {};
    delete st.activeBuffers[''];
  });
}

function applyThemePreset(name) {
  const preset = THEME_PRESETS[name];
  if (!preset) return;
  updateState((state) => {
    state.theme.preset = name;
    state.theme.colors = { ...preset };
  });
  toast(`Tema aplicado: ${name}`, 'info');
}

function refreshAiIndicators() {
  const ready = aiReady(getState().ai);
  const statusEl = $('ai-status');
  if (statusEl) {
    statusEl.dataset.ready = ready ? '1' : '0';
    statusEl.textContent = ready
      ? 'Traducción IA activa: al escribir verás el botón EN en el inbox y «IA · Traducir» en los mensajes recibidos.'
      : 'Traducción IA inactiva: completa URL, Model y API Key para mostrar Traducir / Send-EN.';
  }
  updateInboxMode();
}

async function handleNotificationToggle(checked) {
  if (!checked) {
    updateState((state) => {
      state.notifications.enabled = false;
    });
    return;
  }
  const permission = await requestNotificationPermission();
  if (permission === 'granted') {
    updateState((state) => {
      state.notifications.enabled = true;
    });
    toast('Notificaciones web activadas.', 'success');
  } else if (permission === 'unsupported') {
    updateState((state) => {
      state.notifications.enabled = false;
    });
    toast('Este navegador no soporta notificaciones web.', 'error');
  } else if (permission === 'denied') {
    updateState((state) => {
      state.notifications.enabled = false;
    });
    toast('Permiso denegado. Habilítalo en los ajustes del navegador.', 'error');
  } else {
    updateState((state) => {
      state.notifications.enabled = false;
    });
    toast('No se concedió el permiso de notificaciones.', 'info');
  }
}

async function testNotification() {
  let permission = notificationPermission();
  if (permission !== 'granted' && permission !== 'unsupported') {
    permission = await requestNotificationPermission();
  }
  if (permission === 'granted') {
    if (!getState().notifications.enabled) {
      updateState((state) => {
        state.notifications.enabled = true;
      });
    }
    const ok = showNotification('IRClassic Web', 'Notificación de prueba: todo funciona.', {
      tag: 'irclassic-test',
      renotify: true
    });
    toast(
      ok ? 'Notificación de prueba enviada.' : 'No se pudo mostrar la notificación.',
      ok ? 'success' : 'error'
    );
  } else {
    toast('Activa el permiso de notificaciones en el navegador.', 'error');
  }
}

function renderServerForm(draft) {
  const editing = Boolean(draft.id);
  return `<form id="server-form" class="server-form" autocomplete="off">
    <h3>${editing ? `Editar servidor: ${esc(draft.name || '')}` : 'Nuevo servidor'}</h3>
    <div class="form-grid">
      <label>Nombre
        <input name="name" type="text" data-server-field="name" value="${esc(draft.name)}" placeholder="Libera" required>
      </label>
      <label>Servidor / Host
        <input name="host" type="text" data-server-field="host" value="${esc(draft.host)}" placeholder="irc.libera.chat" autocomplete="off" spellcheck="false" required>
      </label>
      <label>Puerto
        <input name="port" type="number" min="1" max="65535" data-server-field="port" value="${esc(draft.port)}" required>
      </label>
      <label>Nick
        <input name="nick" type="text" data-server-field="nick" value="${esc(draft.nick)}" placeholder="irclassic" autocomplete="off" spellcheck="false" required>
      </label>
      <label class="checkbox-label"><input type="checkbox" data-server-field="tls" ${draft.tls ? 'checked' : ''}> TLS</label>
      <label class="checkbox-label"><input type="checkbox" data-server-field="websocket" ${draft.websocket ? 'checked' : ''}> WebSocket</label>
      <label class="span-2">WebSocket / URL wss:// (o puente WebSocket-TCP)
        <input name="wsUrl" type="text" data-server-field="wsUrl" value="${esc(draft.wsUrl)}" placeholder="wss://irc.ejemplo.org:443/ · puente: wss://mi-puente/?host={host}&amp;port={port}&amp;tls={tls}" autocomplete="off" spellcheck="false">
        <small class="field-hint">URL directa wss:// o plantilla de puente con {host}, {port} y {tls}. Si se deja vacía y WebSocket está activo, se usa wss://host[:puerto]/.</small>
      </label>
      <label class="span-2">Canales (separados por coma)
        <input name="channels" type="text" data-server-field="channels" value="${esc(draft.channels)}" placeholder="#irclassic, #Chile" autocomplete="off" spellcheck="false">
      </label>
      <label>SASL Usuario
        <input name="saslUser" type="text" data-server-field="saslUser" value="${esc(draft.saslUser)}" autocomplete="off" spellcheck="false">
      </label>
      <label>SASL Contraseña
        <input name="saslPass" type="password" data-server-field="saslPass" value="${esc(draft.saslPass)}" autocomplete="new-password">
      </label>
      <label class="span-2">Comando al conectar
        <input name="postCommand" type="text" data-server-field="postCommand" value="${esc(draft.postCommand)}" placeholder="/msg NickServ IDENTIFY usuario contraseña" autocomplete="off" spellcheck="false">
      </label>
      <label class="checkbox-label"><input type="checkbox" data-server-field="autoConnect" ${draft.autoConnect ? 'checked' : ''}> Conectar automáticamente</label>
    </div>
    <div class="form-actions">
      <button type="submit" class="btn btn-primary">Guardar servidor</button>
      <button type="button" class="btn btn-ghost" data-action="server-cancel">Cancelar</button>
    </div>
  </form>`;
}

function renderZonesTab(state) {
  const settings = state.settings;
  const emojiSize = settings.emojiSize || 50;
  const zoneRow = (zoneKey, title, description) => {
    const zone = settings[zoneKey];
    return `<div class="zone-setting card-row">
      <div class="setting-info">
        <strong>${title}</strong>
        <span>${description}</span>
      </div>
      <div class="setting-controls">
        <label class="field-inline">
          <span>Visibilidad</span>
          <select data-zone="${zoneKey}" data-zone-prop="visibility">
            <option value="always" ${zone.visibility === 'always' ? 'selected' : ''}>Siempre mostrar</option>
            <option value="auto" ${zone.visibility === 'auto' ? 'selected' : ''}>Auto-ocultar</option>
          </select>
        </label>
        <div class="segmented" role="group" aria-label="Posición de ${title}">
          <button type="button" class="seg-btn ${zone.side === 'left' ? 'active' : ''}" data-action="set-zone-side" data-zone="${zoneKey}" data-side="left" aria-pressed="${zone.side === 'left' ? 'true' : 'false'}">Izquierda</button>
          <button type="button" class="seg-btn ${zone.side === 'right' ? 'active' : ''}" data-action="set-zone-side" data-zone="${zoneKey}" data-side="right" aria-pressed="${zone.side === 'right' ? 'true' : 'false'}">Derecha</button>
        </div>
      </div>
    </div>`;
  };

  return `<section class="settings-section">
    <div class="section-head">
      <h3>Zonas y posiciones</h3>
      <p>El área de chat siempre está visible y ocupa todo el espacio disponible. En móvil las tres zonas se alternan en la misma ventana.</p>
    </div>
    <div class="zone-settings">
      ${zoneRow('serversZone', 'Lista de servidores y canales', 'Servidores, canales, mensajes privados, indicadores de actividad y acceso rápido a Configuración.')}
      ${zoneRow('usersZone', 'Lista de usuarios', 'Usuarios del canal actual con filtro rápido y acción al pulsar para abrir un privado.')}
      ${zoneRow('emojiZone', 'Panel de emojis', 'Selector de emojis en un panel lateral flotante con cuadrícula, categorías y buscador. En móvil se muestra en la ventana única.')}
      ${zoneRow('inbox', 'Caja de texto / Inbox', 'Muestra acciones con el input vacío y Enviar (más Traducir/Send-EN si la IA está configurada) al escribir.')}
      <div class="topic-bubble-setting card-row">
        <div class="setting-info">
          <strong>Burbuja de Topic de sala</strong>
          <span>Muestra el tema del canal en una burbuja flotante en la parte superior del chat (solo dentro de salas con topic), con botón para desplegarlo o contraerlo.</span>
        </div>
        <div class="setting-controls">
          <label class="checkbox-label"><input type="checkbox" data-setting="topicBubble" ${settings.topicBubble !== false ? 'checked' : ''}> Mostrar burbuja de Topic</label>
        </div>
      </div>
      <div class="hide-events-setting card-row">
        <div class="setting-info">
          <strong>Ocultar eventos de sala</strong>
          <span>Oculta mensajes automáticos que no son enviados por usuarios, como entradas (joins), salidas (parts), desconexiones (quits), expulsiones (kicks), cambios de nick y cambios de tema.</span>
        </div>
        <div class="setting-controls">
          <label class="checkbox-label"><input type="checkbox" data-setting="hideEvents" ${settings.hideEvents ? 'checked' : ''}> Ocultar eventos de sala</label>
        </div>
      </div>
      <div class="emoji-size-setting card-row">
        <div class="setting-info">
          <strong>Tamaño de emojis y ancho de paneles</strong>
          <span>Ajusta el tamaño de emojis y categorías (4 emojis por fila) y el ancho uniforme de los paneles laterales.</span>
        </div>
        <div class="setting-controls">
          <label class="field-inline">
            <span>Tamaño</span>
            <input type="range" min="40" max="60" step="1" data-setting="emojiSize" value="${emojiSize}" aria-label="Tamaño de emojis en píxeles">
          </label>
          <code data-emoji-size-value>${emojiSize} px</code>
          <button type="button" class="btn btn-small" data-action="reset-emoji-size">Restablecer 50 px</button>
        </div>
      </div>
    </div>
    <div class="settings-inline-actions">
      <button type="button" class="btn" data-action="swap-sides">⇄ Intercambiar lados</button>
      <label class="checkbox-label"><input type="checkbox" data-setting="timestamps" ${settings.timestamps !== false ? 'checked' : ''}> Mostrar hora en los mensajes</label>
    </div>
    <p class="section-hint">«Auto-ocultar» pliega la zona al elegir un canal o usuario o al enviar, y se vuelve a abrir con su botón. «Siempre mostrar» la mantiene visible. El botón ⇄ intercambia a la vez las listas laterales y los botones del inbox.</p>
  </section>`;
}

function renderServersTab(state) {
  const list = state.servers
    .map((server) => {
      const flags = [
        server.tls ? 'TLS' : null,
        server.websocket ? 'WebSocket' : null,
        server.saslUser ? 'SASL' : null
      ]
        .filter(Boolean)
        .join(' · ') || 'TCP';
      return `<div class="server-config-card">
        <div class="server-config-main">
          <strong>${esc(server.name)}</strong>
          <span class="server-config-meta">${esc(server.host)}:${esc(server.port)} · ${esc(flags)}</span>
          <span class="server-config-meta">Nick: ${esc(server.nick)}${server.channels ? ` · Canales: ${esc(server.channels)}` : ''}${server.autoConnect ? ' · Auto-conectar' : ''}</span>
          ${server.wsUrl ? `<span class="server-config-meta">URL WS: ${esc(server.wsUrl)}</span>` : ''}
        </div>
        <div class="server-config-actions">
          <button type="button" class="btn btn-small" data-action="server-connect" data-server-id="${esc(server.id)}">Conectar</button>
          <button type="button" class="btn btn-small" data-action="server-edit" data-server-id="${esc(server.id)}">Editar</button>
          <button type="button" class="btn btn-small btn-danger" data-action="server-delete" data-server-id="${esc(server.id)}">Eliminar</button>
        </div>
      </div>`;
    })
    .join('');

  return `<section class="settings-section">
    <div class="section-head">
      <h3>Servidores</h3>
      <p>Servidores preconfigurados (Libera, Zona y Mango) y personalizados. Todos los parámetros se pueden editar.</p>
    </div>
    <div class="server-config-list">
      ${list || '<p class="empty-hint">No hay servidores configurados. Agrega uno con el formulario.</p>'}
    </div>
    <div class="server-form-wrap">
      ${ui.serverDraft ? renderServerForm(ui.serverDraft) : '<button type="button" class="btn btn-primary" data-action="server-new">＋ Agregar servidor</button>'}
    </div>
  </section>`;
}

function renderThemesTab(state) {
  const colors = state.theme.colors;
  const activePreset = state.theme.preset;
  const presetsHtml = Object.entries(THEME_PRESETS)
    .map(
      ([name, palette]) => `<button type="button" class="theme-card ${name === activePreset ? 'active' : ''}" data-action="theme-preset" data-preset="${esc(name)}" aria-pressed="${name === activePreset ? 'true' : 'false'}">
        <span class="theme-swatches" aria-hidden="true">
          <i style="background:${palette.background}"></i>
          <i style="background:${palette.bubble}"></i>
          <i style="background:${palette.accent}"></i>
          <i style="background:${palette.text}"></i>
        </span>
        <strong>${esc(name)}</strong>
        <span class="theme-preview-text" style="color:${palette.text};background:${palette.background}">Aa <em style="color:${palette.accent}">#a68c44</em></span>
      </button>`
    )
    .join('');

  // Panel de tipografía
  const typographyHtml = `<div class="typography-panel card-panel">
    <div class="card-panel-head"><strong>Tipografía</strong><span>Fuente y tamaño</span></div>
    <div class="font-select">
      <label for="font-family">Fuente</label>
      <select data-theme-font="family">
        ${Object.entries(FONT_PRESETS)
          .map(([key, preset]) => `<option value="${key}" ${key === state.theme.fontFamily ? 'selected' : ''}>${preset.label}</option>`)
          .join('')}
      </select>
      <input type="range" min="13" max="22" step="1" data-theme-font="size" value="${state.theme.fontSize || 17}" aria-label="Tamaño de fuente en píxeles">
      <code data-font-size-value>${state.theme.fontSize || 17} px</code>
      <button type="button" class="btn btn-small" data-action="reset-font">Restablecer 17 px</button>
    </div>
  </div>`;

  const fields = [
    ['background', 'Fondo'],
    ['bubble', 'Burbuja'],
    ['border', 'Borde'],
    ['accent', 'Acento dorado'],
    ['text', 'Texto primario'],
    ['mention', 'Menciones']
  ]
    .map(
      ([key, label]) => `<label class="color-field">
        <span>${label}</span>
        <div class="color-input-wrap">
          <input type="color" data-theme-color="${key}" value="${colors[key]}" aria-label="${label}">
          <code data-theme-hex="${key}">${colors[key]}</code>
        </div>
      </label>`
    )
    .join('');

  return `<section class="settings-section">
    <div class="section-head">
      <h3>Temas</h3>
      <p>Preconfiguraciones de color. Elige una y edítala en vivo: los cambios se aplican al instante.</p>
    </div>
    ${typographyHtml}
    <div class="theme-presets">${presetsHtml}</div>
    <div class="theme-colors card-panel">
      <div class="card-panel-head"><strong>Edición en vivo</strong><span>Tema base: ${esc(activePreset)}</span></div>
      <div class="color-grid">${fields}</div>
      <div class="settings-inline-actions">
        <button type="button" class="btn" data-action="theme-preset" data-preset="${esc(activePreset)}">Restablecer colores del preset</button>
      </div>
    </div>
  </section>`;
}

function renderAiTab(state) {
  const ai = state.ai;
  const ready = aiReady(ai);
  return `<section class="settings-section">
    <div class="section-head">
      <h3>Traducción IA</h3>
      <p>Endpoint compatible con OpenAI. La traducción solo se activa cuando URL, Model y API Key están completos. Los datos se guardan únicamente en este navegador.</p>
    </div>
    <div class="card-panel">
      <div class="form-grid">
        <label class="span-2">URL
          <input id="ai-url" type="url" data-ai-field="url" value="${esc(ai.url)}" placeholder="https://api.openai.com/v1" autocomplete="off" spellcheck="false">
        </label>
        <label>Model
          <input id="ai-model" type="text" data-ai-field="model" value="${esc(ai.model)}" placeholder="gpt-4o-mini" autocomplete="off" spellcheck="false">
        </label>
        <label>API Key
          <input id="ai-api-key" type="password" data-ai-field="apiKey" value="${esc(ai.apiKey)}" placeholder="sk-…" autocomplete="off" spellcheck="false">
        </label>
      </div>
      <p id="ai-status" class="status-note" data-ready="${ready ? '1' : '0'}">${
        ready
          ? 'Traducción IA activa: al escribir verás el botón EN en el inbox y «IA · Traducir» en los mensajes recibidos.'
          : 'Traducción IA inactiva: completa URL, Model y API Key para mostrar Traducir / Send-EN.'
      }</p>
    </div>
  </section>`;
}

function renderUploadTab(state) {
  const upload = state.upload;
  const providers = [
    ['litterbox', 'Litterbox (sin clave, temporal)'],
    ['imagekit', 'ImageKit (Private Key)'],
    ['imgbb', 'ImgBB (API Key)'],
    ['custom', 'Personalizado (URL + clave opcional)']
  ];
  const providerOptions = providers
    .map(
      ([value, label]) =>
        `<option value="${value}" ${upload.provider === value ? 'selected' : ''}>${esc(label)}</option>`
    )
    .join('');
  const times = ['1h', '12h', '24h', '72h']
    .map(
      (time) =>
        `<option value="${time}" ${upload.litterboxTime === time ? 'selected' : ''}>${time}</option>`
    )
    .join('');

  return `<section class="settings-section">
    <div class="section-head">
      <h3>Subida de archivos</h3>
      <p>Sube imágenes o archivos a servicios de terceros mediante FormData y comparte su URL en el chat.</p>
    </div>
    <div class="card-panel">
      <div class="form-grid">
        <label>Servicio
          <select data-upload-field="provider">${providerOptions}</select>
        </label>
        <label>Duración Litterbox
          <select data-upload-field="litterboxTime">${times}</select>
        </label>
        <label class="span-2">URL del servicio (opcional)
          <input id="upload-custom-url" type="url" data-upload-field="customUrl" value="${esc(upload.customUrl)}" placeholder="https://… (endpoint personalizado o alternativo)" autocomplete="off" spellcheck="false">
        </label>
        <label class="span-2">API Key / Private Key (opcional según servicio)
          <input id="upload-api-key" type="password" data-upload-field="apiKey" value="${esc(upload.apiKey)}" placeholder="Requerida para ImageKit e ImgBB" autocomplete="off" spellcheck="false">
        </label>
      </div>
      <div class="settings-inline-actions">
        <label class="checkbox-label"><input type="checkbox" data-upload-field="autoUpload" ${upload.autoUpload ? 'checked' : ''}> Subir automáticamente al elegir o pegar imagen/archivo</label>
      </div>
      <p class="section-hint">Litterbox no requiere clave. ImgBB e ImageKit usan la API Key indicada arriba. El servicio personalizado envía el archivo como <code>file</code> y usa la clave como <code>Authorization: Bearer</code>. Con la subida automática activada, al pegar una imagen o archivo se sube al instante y se inserta la URL en el inbox.</p>
    </div>
  </section>`;
}

function renderNotificationsTab(state) {
  const permission = notificationPermission();
  const permissionLabels = {
    granted: 'Permiso concedido',
    denied: 'Permiso denegado (cámbialo en los ajustes del navegador)',
    default: 'Permiso no solicitado',
    unsupported: 'Notificaciones no soportadas en este navegador'
  };
  const label = permissionLabels[permission] || permission;
  return `<section class="settings-section">
    <div class="section-head">
      <h3>Notificaciones</h3>
      <p>Notificaciones web opcionales mediante la Notification API para mensajes privados y menciones cuando la pestaña no está activa.</p>
    </div>
    <div class="card-panel">
      <div class="settings-inline-actions column">
        <label class="checkbox-label"><input type="checkbox" data-setting="notifications" ${state.notifications.enabled ? 'checked' : ''} ${permission === 'unsupported' ? 'disabled' : ''}> Activar notificaciones web</label>
        <span class="status-note">Estado del permiso: <strong>${esc(label)}</strong></span>
      </div>
      <div class="settings-inline-actions">
        <button type="button" class="btn" data-action="test-notification">Enviar notificación de prueba</button>
      </div>
    </div>
  </section>`;
}

function captureSettingsFocus() {
  const active = document.activeElement;
  if (!active || !els.settingsPanel.contains(active)) return null;
  const info = { start: null, end: null, key: null, attr: null, value: null };
  if (active.id) {
    info.key = 'id';
    info.value = active.id;
  } else if (active.dataset) {
    const attrs = ['serverField', 'aiField', 'uploadField', 'themeColor', 'zoneProp', 'zone', 'setting'];
    for (const attr of attrs) {
      if (active.dataset[attr] !== undefined && active.dataset[attr] !== '') {
        info.key = 'data';
        info.attr = attr;
        info.value = active.dataset[attr];
        break;
      }
    }
  }
  if (!info.key) return null;
  try {
    info.start = active.selectionStart;
    info.end = active.selectionEnd;
  } catch (_) {
    // inputs sin selección
  }
  return info;
}

function restoreSettingsFocus(info) {
  if (!info) return;
  let target = null;
  if (info.key === 'id') {
    target = document.getElementById(info.value);
  } else if (info.key === 'data') {
    const dataAttr = `data-${String(info.attr).replace(/[A-Z]/g, (ch) => `-${ch.toLowerCase()}`)}`;
    const safeValue = String(info.value).replace(/["\\]/g, '\\$&');
    target = els.settingsPanel.querySelector(`[${dataAttr}="${safeValue}"]`);
  }
  if (target && typeof target.focus === 'function') {
    target.focus({ preventScroll: true });
    if (
      typeof info.start === 'number' &&
      info.start >= 0 &&
      typeof target.setSelectionRange === 'function'
    ) {
      try {
        target.setSelectionRange(info.start, info.end ?? info.start);
      } catch (_) {
        // ignorar tipos sin selección
      }
    }
  }
}

function renderSettings(state) {
  const focused = captureSettingsFocus();
  const previousScroll = ui.resetSettingsScroll ? 0 : els.settingsPanel.scrollTop;
  ui.resetSettingsScroll = false;

  const tabs = [
    ['zones', 'Zonas'],
    ['servers', 'Servidores'],
    ['themes', 'Temas'],
    ['ai', 'Traducción IA'],
    ['upload', 'Archivos'],
    ['notifications', 'Notificaciones']
  ];
  const activeTab = tabs.some(([id]) => id === ui.settingsTab) ? ui.settingsTab : 'zones';
  ui.settingsTab = activeTab;

  const query = ui.settingsQuery.trim().toLowerCase();
  let content;
  if (query) {
    content = [
      renderZonesTab(state),
      renderServersTab(state),
      renderThemesTab(state),
      renderAiTab(state),
      renderUploadTab(state),
      renderNotificationsTab(state)
    ].join('');
  } else {
    switch (activeTab) {
      case 'servers':
        content = renderServersTab(state);
        break;
      case 'themes':
        content = renderThemesTab(state);
        break;
      case 'ai':
        content = renderAiTab(state);
        break;
      case 'upload':
        content = renderUploadTab(state);
        break;
      case 'notifications':
        content = renderNotificationsTab(state);
        break;
      case 'zones':
      default:
        content = renderZonesTab(state);
        break;
    }
  }

  const tabsHtml = tabs
    .map(
      ([id, label]) =>
        `<button type="button" class="settings-tab ${id === activeTab ? 'active' : ''}" role="tab" aria-selected="${id === activeTab ? 'true' : 'false'}" data-action="settings-tab" data-settings-tab="${id}">${label}</button>`
    )
    .join('');

  els.settingsPanel.innerHTML = `<div class="settings-inner">
    <div class="settings-head">
      <div>
        <h2>Configuración</h2>
        <p class="settings-sub">IRClassic Web · los cambios se guardan en este navegador</p>
      </div>
      <button type="button" class="btn btn-ghost" data-action="close-settings">Volver al chat</button>
    </div>
    <nav class="settings-tabs" role="tablist" aria-label="Secciones de configuración">${tabsHtml}</nav>
    <div class="settings-content">${content}</div>
  </div>
  <div class="settings-search-wrap panel-search-wrap">
    <input id="settings-search" class="text-input" type="search" placeholder="Buscar en configuración…" value="${esc(ui.settingsQuery)}" autocomplete="off" spellcheck="false" aria-label="Buscar en configuración">
  </div>`;
  els.settingsPanel.scrollTop = previousScroll;
  applySettingsFilter();
  restoreSettingsFocus(focused);
}

function applySettingsFilter() {
  const query = ui.settingsQuery.trim().toLowerCase();
  const cards = els.settingsPanel.querySelectorAll(
    '.card-row, .card-panel, .server-config-card, .theme-card'
  );
  cards.forEach((card) => {
    const match = !query || String(card.textContent || '').toLowerCase().includes(query);
    card.classList.toggle('search-hidden', !match);
  });
  els.settingsPanel.querySelectorAll('.settings-section').forEach((section) => {
    if (!query) {
      section.classList.remove('search-hidden');
      return;
    }
    const hasMatch = section.querySelector(
      '.card-row:not(.search-hidden), .card-panel:not(.search-hidden), .server-config-card:not(.search-hidden), .theme-card:not(.search-hidden)'
    );
    section.classList.toggle('search-hidden', !hasMatch);
  });
}

// ---------------------------------------------------------------------------
// Renderizado de zonas
// ---------------------------------------------------------------------------

function renderChatHeader(view, state, settingsOpen) {
  const server = view.activeServer;
  let title = 'IRClassic Web';
  let subtitle = 'Selecciona o agrega un servidor';

  if (settingsOpen) {
    title = 'Configuración';
    subtitle = 'IRClassic Web · ajustes guardados en este navegador';
  } else if (view.activeBuffer) {
    const buffer = view.activeBuffer;
    title = buffer.name;
    if (buffer.kind === 'channel') {
      subtitle = buffer.topic || (buffer.joined ? 'Canal' : 'Uniéndose al canal…');
    } else if (buffer.kind === 'query') {
      subtitle = `Mensaje privado con ${buffer.name}`;
    } else if (buffer.kind === 'server') {
      subtitle = server
        ? `${server.host}:${server.port} · ${view.nick || server.nick}`
        : 'Consola del servidor';
    }
  } else if (server) {
    title = server.name;
    subtitle = `${server.host}:${server.port}`;
  }

  els.chatTitle.textContent = title;
  els.chatSubtitle.textContent = subtitle;

  const status = server?.status || 'disconnected';
  const labels = {
    connected: 'Conectado',
    connecting: 'Conectando',
    reconnecting: 'Reconectando',
    disconnected: 'Desconectado',
    error: 'Error'
  };
  els.connectionPill.dataset.status = status;
  els.connectionPill.textContent = labels[status] || status;
  els.connectionPill.title = status === 'connected' && view.nick
    ? `Conectado como ${view.nick}`
    : server?.statusText || labels[status] || '';
}

function renderServerList(view) {
  if (!view.servers.length) {
    els.serverList.innerHTML = `<div class="empty-state">
      <p>No hay servidores configurados.</p>
      <button type="button" class="btn btn-primary" data-action="new-server">Agregar servidor</button>
    </div>`;
    return;
  }

  const labels = {
    connected: 'Conectado',
    connecting: 'Conectando',
    reconnecting: 'Reconectando',
    disconnected: 'Desconectado',
    error: 'Error'
  };

  const parts = [];
  const filter = ui.serverFilter.trim().toLowerCase();
  for (const server of view.servers) {
    const isActiveServer = server.id === view.activeServerId;
    const activeKey = isActiveServer && !view.settingsOpen ? view.activeBufferKey : '';
    const canDisconnect = ['connected', 'connecting', 'reconnecting'].includes(server.status);
    const statusLabel = labels[server.status] || server.status;
    const serverMatches = !filter ||
      server.name.toLowerCase().includes(filter) ||
      String(server.host || '').toLowerCase().includes(filter) ||
      String(server.nick || '').toLowerCase().includes(filter);
    const matchingBuffers = !filter || serverMatches
      ? server.buffers
      : server.buffers.filter((buffer) => String(buffer.name || '').toLowerCase().includes(filter));
    if (filter && !serverMatches && !matchingBuffers.length) continue;

    let buffersHtml = '';
    for (const buffer of matchingBuffers) {
      const active = activeKey === buffer.key;
      const kindLabel = buffer.kind === 'channel' ? '#' : '@';
      buffersHtml += `<div class="buffer-row ${active ? 'active' : ''}">
        <button type="button" class="buffer-item" data-open-buffer data-server="${esc(server.id)}" data-buffer="${esc(buffer.key)}" title="${esc(buffer.kind === 'channel' ? `Abrir ${buffer.name}` : `Privado con ${buffer.name}`)}">
          <span class="buffer-icon" aria-hidden="true">${kindLabel}</span>
          <span class="buffer-name">${esc(buffer.name)}</span>
          ${buffer.unread ? `<span class="badge ${buffer.mention ? 'badge-mention' : ''}">${buffer.unread > 99 ? '99+' : buffer.unread}</span>` : ''}
        </button>
        <button type="button" class="buffer-close" data-close-buffer data-server="${esc(server.id)}" data-buffer="${esc(buffer.key)}" title="Cerrar ${esc(buffer.name)}" aria-label="Cerrar ${esc(buffer.name)}">×</button>
      </div>`;
    }
    if (!buffersHtml) {
      buffersHtml = filter ? '' : '<p class="server-empty">Sin canales abiertos</p>';
    }

    parts.push(`<section class="server-group ${isActiveServer ? 'active-server' : ''}" data-server-id="${esc(server.id)}">
      <div class="server-row">
        <button type="button" class="server-name-btn" data-open-server="${esc(server.id)}" title="${esc(server.statusText || statusLabel)}">
          <span class="status-dot" data-status="${esc(server.status)}" aria-hidden="true"></span>
          <span class="server-name">${esc(server.name)}</span>
          ${server.unreadTotal ? `<span class="badge">${server.unreadTotal > 99 ? '99+' : server.unreadTotal}</span>` : ''}
        </button>
        <div class="server-row-actions">
          <button type="button" class="mini-btn" data-edit-server="${esc(server.id)}" title="Editar servidor" aria-label="Editar ${esc(server.name)}">⚙</button>
          ${
            canDisconnect
              ? `<button type="button" class="mini-btn" data-disconnect-server="${esc(server.id)}" title="Desconectar" aria-label="Desconectar ${esc(server.name)}">■</button>`
              : `<button type="button" class="mini-btn" data-connect-server="${esc(server.id)}" title="Conectar" aria-label="Conectar ${esc(server.name)}">▶</button>`
          }
        </div>
      </div>
      <div class="server-buffers">${buffersHtml}</div>
    </section>`);
  }
  if (filter && !parts.length) {
    els.serverList.innerHTML = '<p class="empty-hint">Sin resultados para el filtro.</p>';
    return;
  }
  els.serverList.innerHTML = parts.join('');
}

function renderUsers(view) {
  const buffer = view.activeBuffer;
  let users = [];
  if (buffer && buffer.kind === 'channel') users = buffer.users || [];
  else if (buffer && buffer.kind === 'query') users = [{ nick: buffer.name, modes: '' }];

  const filter = ui.userFilter.trim().toLowerCase();
  const filtered = filter
    ? users.filter((user) => user.nick.toLowerCase().includes(filter))
    : [...users];

  const rank = (modes) => {
    let score = 0;
    if (modes.includes('~')) score += 16;
    if (modes.includes('&')) score += 8;
    if (modes.includes('@')) score += 4;
    if (modes.includes('%')) score += 2;
    if (modes.includes('+')) score += 1;
    return score;
  };
  filtered.sort((a, b) => {
    const diff = rank(b.modes || '') - rank(a.modes || '');
    if (diff !== 0) return diff;
    return a.nick.localeCompare(b.nick, 'es', { sensitivity: 'base' });
  });

  els.usersCount.textContent = String(users.length);

  if (!filtered.length) {
    let hint = 'Los usuarios aparecen en los canales.';
    if (!buffer) hint = 'Abre un canal para ver sus usuarios.';
    else if (buffer.kind === 'channel') {
      hint = users.length ? 'Sin resultados para el filtro.' : 'Aún no hay usuarios en este canal.';
    } else if (buffer.kind === 'query') {
      hint = 'Sin usuarios.';
    } else {
      hint = 'Abre un canal para ver sus usuarios.';
    }
    els.usersList.innerHTML = `<p class="empty-hint">${esc(hint)}</p>`;
    return;
  }

  const isLightBg = hexLuminance(getState().theme?.colors?.background || '#151417') > 0.55;

  els.usersList.innerHTML = filtered
    .map((user) => {
      const mode = user.modes ? user.modes[0] : '';
      const modeName = {
        '~': 'owner',
        '&': 'admin',
        '@': 'op',
        '%': 'halfop',
        '+': 'voice'
      }[mode] || '';
      const isSelf = view.nick && user.nick.toLowerCase() === view.nick.toLowerCase();
      return `<button type="button" class="user-item ${isSelf ? 'is-self' : ''}" data-user="${esc(user.nick)}" title="${esc(modeName ? `${user.nick} (${modeName}) · abrir mensaje privado` : `${user.nick} · abrir mensaje privado`)}">
        ${user.modes ? `<span class="user-mode" aria-hidden="true">${esc(user.modes)}</span>` : ''}
        <span class="user-nick" style="color: ${nickColor(user.nick, isLightBg)}">${esc(user.nick)}</span>
      </button>`;
    })
    .join('');
}

function renderMessages(view, state) {
  const container = els.messages;
  const buffer = view.activeBuffer;
  const bufferKey = `${view.activeServerId}|${buffer?.key || ''}`;
  const changedBuffer = ui.lastMessagesKey !== bufferKey;
  if (changedBuffer) {
    ui.lastMessagesKey = bufferKey;
    ui.autoScroll = true;
  }

  if (!buffer) {
    container.innerHTML = '';
    return;
  }

  const ready = aiReady(state.ai);
  const isLightBg = hexLuminance((state.theme?.colors?.background || '#151417').replace('#', '')) > 0.55;
  const byMsgId = new Map();
  for (const message of buffer.messages) {
    if (message.msgid) byMsgId.set(message.msgid, message);
  }
  const html = [];

  const bodyFor = (message) => {
    if (message.type === 'action') {
      return `* ${esc(message.nick)} ${renderMessageBody(message.text)}`;
    }
    if (message.type === 'notice') {
      return `-${esc(message.nick)}- ${renderMessageBody(message.text)}`;
    }
    return renderMessageBody(message.text);
  };
  const translationFor = (message) =>
    message.translated
      ? `<div class="msg-translation"><span class="translation-label">Traducción IA</span><div class="translation-text">${renderMessageBody(message.translated)}</div></div>`
      : '';
  const isGroupable = (message) => message.type === 'chat' || message.type === 'action';
  const mentionFor = (message) =>
    !message.self && message.type !== 'notice' && isMentionText(message.text, view.nick);

  const renderMessageRow = (group) => {
    const first = group[0];
    const mention = mentionFor(first);
    const timeHtml = state.settings.timestamps !== false
      ? `<span class="msg-time">${formatTime(first.time)}</span>`
      : '';
    const translateBtn = ready && !first.self && first.type !== 'notice'
      ? `<button type="button" class="msg-translate-btn" data-translate-msg="${esc(first.id)}" title="Traducir con IA" ${first.translating ? 'disabled' : ''}>${first.translating ? '…' : 'IA · Traducir'}</button>`
      : '';
    let quoteHtml = '';
    if (first.replyTo) {
      const quoted = byMsgId.get(first.replyTo);
      const quotedNick = quoted?.nick || '';
      const quotedText = quoted ? renderMessageBody(quoted.text) : 'Mensaje citado';
      quoteHtml = `<div class="msg-quote">${
        quotedNick
          ? `<span class="msg-quote-nick" style="color: ${nickColor(quotedNick, isLightBg)}">${esc(quotedNick)}</span>`
          : ''
      }<span class="msg-quote-text">${quotedText}</span></div>`;
    }
    const linesHtml = group
      .map(
        (message, index) =>
          `<div class="msg-text${index > 0 ? ' msg-grouped-line' : ''}">${bodyFor(message)}</div>${translationFor(message)}`
      )
      .join('');
    html.push(`<div class="msg-row ${first.self ? 'own' : ''} ${mention ? 'mention' : ''} ${first.type === 'action' ? 'action' : ''} ${first.type === 'notice' ? 'notice' : ''}" data-msg-id="${esc(first.id)}">
      <div class="msg-bubble">
        ${quoteHtml}
        <div class="msg-meta">
          <span class="msg-nick" style="color: ${nickColor(first.nick, isLightBg)}">${esc(first.nick)}</span>
          <span class="msg-meta-right">${translateBtn}${timeHtml}</span>
        </div>
        ${linesHtml}
      </div>
    </div>`);
  };

  if (!buffer.messages.length) {
    if (buffer.kind === 'channel') {
      html.push(`<div class="chat-empty">
        <strong>${esc(buffer.name)}</strong>
        <span>${buffer.joined ? 'Aún no hay mensajes. Escribe abajo para participar.' : 'Esperando respuesta del servidor para unirte al canal…'}</span>
      </div>`);
    } else if (buffer.kind === 'query') {
      html.push(`<div class="chat-empty">
        <strong>${esc(buffer.name)}</strong>
        <span>Inicia la conversación con un mensaje privado.</span>
      </div>`);
    } else if (buffer.kind === 'server') {
      const server = view.activeServer;
      const status = server?.status || 'disconnected';
      const busy = ['connecting', 'reconnecting'].includes(status);
      html.push(`<div class="chat-empty server-empty-state">
        <strong>${esc(server?.name || buffer.name)}</strong>
        <span>${esc(
          status === 'connected'
            ? `Conectado como ${view.nick || ''}. Selecciona un canal o escribe /join #canal.`
            : server?.statusText || 'Desconectado. Conéctate para empezar.'
        )}</span>
        ${
          status === 'connected'
            ? ''
            : `<button type="button" class="btn btn-primary" data-action="connect-active-server" data-server-id="${esc(view.activeServerId)}" ${busy ? 'disabled' : ''}>${busy ? 'Conectando…' : 'Conectar'}</button>`
        }
      </div>`);
    }
  } else {
    const messages = buffer.messages;
    for (let i = 0; i < messages.length; i += 1) {
      const message = messages[i];
      if (
        state.settings.hideEvents &&
        ['system', 'error', 'join', 'part', 'quit', 'kick', 'nick', 'topic'].includes(message.type)
      ) {
        continue;
      }
      if (message.type === 'system' || message.type === 'error') {
        html.push(`<div class="msg-system ${message.type === 'error' ? 'msg-error' : ''}">${renderMessageBody(message.text)}</div>`);
        continue;
      }
      if (['join', 'part', 'quit', 'kick', 'nick', 'topic'].includes(message.type)) {
        html.push(`<div class="msg-system msg-event">${renderMessageBody(message.text)}</div>`);
        continue;
      }

      if (!isGroupable(message)) {
        renderMessageRow([message]);
        continue;
      }

      const mention = mentionFor(message);
      const group = [message];
      let j = i + 1;
      while (j < messages.length) {
        const next = messages[j];
        if (!isGroupable(next)) break;
        if (next.type !== message.type) break;
        if (String(next.nick || '').toLowerCase() !== String(message.nick || '').toLowerCase()) break;
        if (Boolean(next.self) !== Boolean(message.self)) break;
        if (next.replyTo) break;
        if (mentionFor(next) !== mention) break;
        group.push(next);
        j += 1;
      }
      renderMessageRow(group);
      i = j - 1;
    }
  }

  container.innerHTML = html.join('');
  if (ui.autoScroll || changedBuffer) {
    container.scrollTop = container.scrollHeight;
  }
}

function renderTopicBubble(view, state, settingsOpen) {
  const bubble = els.topicBubble;
  if (!bubble) return;

  const buffer = view.activeBuffer;
  const isChannel = Boolean(buffer && buffer.kind === 'channel');
  const topic = isChannel ? String(buffer.topic || '').trim() : '';
  const enabled = state.settings.topicBubble !== false;
  const visible = Boolean(!settingsOpen && isChannel && topic && enabled);

  const bubbleKey = visible ? `${view.activeServerId}|${buffer.key}` : '';
  if (bubbleKey !== ui.topicBufferKey) {
    ui.topicBufferKey = bubbleKey;
    ui.topicExpanded = false;
  }

  bubble.classList.toggle('hidden', !visible);
  bubble.classList.toggle('expanded', visible && ui.topicExpanded);
  if (!visible) return;

  if (els.topicText) {
    if (els.topicText.textContent !== topic) els.topicText.textContent = topic;
    els.topicText.title = ui.topicExpanded ? '' : topic;
  }
  if (els.topicToggleBtn) {
    const label = ui.topicExpanded ? 'Contraer topic' : 'Desplegar topic completo';
    els.topicToggleBtn.textContent = ui.topicExpanded ? '▴' : '▾';
    els.topicToggleBtn.setAttribute('aria-expanded', ui.topicExpanded ? 'true' : 'false');
    els.topicToggleBtn.title = label;
    els.topicToggleBtn.setAttribute('aria-label', label);
  }
}

function render() {
  if (!ui.initialized) return;
  const state = getState();
  const view = app.getView();
  applyTheme(state);

  const settingsOpen = view.settingsOpen;
  els.app.dataset.mobileView = ui.mobileView;

  const serversZone = state.settings.serversZone;
  const usersZone = state.settings.usersZone;
  const emojiZone = state.settings.emojiZone;
  const inbox = state.settings.inbox;

  els.zoneServers.dataset.side = serversZone.side;
  els.zoneUsers.dataset.side = usersZone.side;
  els.zoneServers.classList.toggle('zone-collapsed', !serversZone.open);
  els.zoneUsers.classList.toggle('zone-collapsed', !usersZone.open);

  if (els.zoneEmoji && emojiZone) {
    els.zoneEmoji.dataset.side = emojiZone.side;
    els.zoneEmoji.classList.toggle('zone-collapsed', !emojiZone.open);
  }

  els.inbox.dataset.side = inbox.side;
  const inboxVisible = !settingsOpen && inbox.open;
  els.inbox.classList.toggle('hidden', !inboxVisible);
  els.inboxRestoreWrap.classList.toggle('hidden', settingsOpen || inbox.open);

  document.querySelectorAll('.mobile-tab').forEach((tab) => {
    const active = tab.dataset.mobileTab === ui.mobileView;
    tab.classList.toggle('active', active);
    tab.setAttribute('aria-selected', active ? 'true' : 'false');
  });

  renderChatHeader(view, state, settingsOpen);
  renderTopicBubble(view, state, settingsOpen);
  renderServerList(view);
  renderUsers(view);

  const settingsFooterBtn = $('settings-footer-btn');
  if (settingsFooterBtn) settingsFooterBtn.classList.toggle('active', settingsOpen);

  if (settingsOpen) {
    els.messages.classList.add('hidden');
    els.settingsPanel.classList.remove('hidden');
    renderSettings(state);
  } else {
    els.settingsPanel.classList.add('hidden');
    els.messages.classList.remove('hidden');
    renderMessages(view, state);
  }

  const ref = `${view.activeServerId}|${view.activeBufferKey}`;
  if (ref !== ui.lastBufferRef) {
    ui.lastBufferRef = ref;
    ui.autoScroll = true;
    els.messageInput.value = settingsOpen ? '' : app.getDraft();
    autoResizeInput();
  }

  updateInboxMode();
}

// ---------------------------------------------------------------------------
// Eventos
// ---------------------------------------------------------------------------

function handleSettingsEvent(event) {
  const target = event.target;
  if (!(target instanceof Element)) return;
  const type = event.type;

  if (target.id === 'settings-search') {
    if (type !== 'input') return;
    ui.settingsQuery = target.value;
    renderSettings(getState());
    return;
  }

  const serverField = target.dataset.serverField;
  if (serverField) {
    if (!ui.serverDraft) ui.serverDraft = blankServer();
    ui.serverDraft[serverField] = target.type === 'checkbox' ? target.checked : target.value;
    return;
  }

  if (target.dataset.aiField) {
    if (type !== 'input') return;
    const field = target.dataset.aiField;
    updateState((state) => {
      state.ai[field] = target.value;
    }, { silent: true });
    refreshAiIndicators();
    return;
  }

  if (target.dataset.uploadField) {
    const field = target.dataset.uploadField;
    if (target.tagName === 'SELECT' || target.type === 'checkbox') {
      if (type !== 'change') return;
      updateState((state) => {
        if (field === 'autoUpload') state.upload.autoUpload = target.checked;
        else state.upload[field] = target.value;
      });
      return;
    }
    if (type !== 'input') return;
    updateState((state) => {
      state.upload[field] = target.value;
    }, { silent: true });
    return;
  }

  if (target.dataset.themeColor) {
    if (type !== 'input') return;
    const key = target.dataset.themeColor;
    if (!/^#[0-9a-fA-F]{6}$/.test(target.value)) return;
    const value = target.value.toLowerCase();
    updateState((state) => {
      state.theme.colors[key] = value;
    }, { silent: true });
    applyTheme(getState());
    const label = document.querySelector(`[data-theme-hex="${key}"]`);
    if (label) label.textContent = value;
    return;
  }

  if (target.dataset.themeFont) {
    if (target.dataset.themeFont === 'family') {
      if (type !== 'change') return;
      const family = target.value;
      updateState((state) => {
        state.theme.fontFamily = family;
      }, { silent: true });
      applyTheme(getState());
      return;
    }
    if (target.dataset.themeFont === 'size') {
      if (type !== 'input' && type !== 'change') return;
      const size = Math.min(22, Math.max(13, Math.round(Number(target.value) || 17)));
      updateState((state) => {
        state.theme.fontSize = size;
      }, { silent: true });
      applyTheme(getState());
      const valueEl = document.querySelector('[data-font-size-value]');
      if (valueEl) valueEl.textContent = `${size} px`;
      return;
    }
    if (target.dataset.themeFont === 'reset' && target.textContent.includes('Restablecer')) {
      updateState((state) => {
        state.theme.fontFamily = 'system';
        state.theme.fontSize = 17;
      }, { silent: true });
      applyTheme(getState());
      const sizeEl = document.querySelector('[data-theme-font="size"]');
      if (sizeEl) sizeEl.value = '17';
      const valueEl = document.querySelector('[data-font-size-value]');
      if (valueEl) valueEl.textContent = '17 px';
      return;
    }
  }

  if (target.dataset.zoneProp === 'visibility') {
    if (type !== 'change') return;
    const zoneKey = target.dataset.zone;
    updateState((state) => {
      const zone = state.settings[zoneKey];
      if (!zone) return;
      zone.visibility = target.value === 'auto' ? 'auto' : 'always';
      zone.open = zone.visibility === 'always';
      if (zone.open && !isMobileViewport() && SIDE_ZONE_KEYS.includes(zoneKey)) {
        closeSameSideZones(state, zoneKey);
      }
    });
    return;
  }

  if (target.dataset.setting === 'timestamps') {
    if (type !== 'change') return;
    updateState((state) => {
      state.settings.timestamps = target.checked;
    });
    return;
  }

  if (target.dataset.setting === 'topicBubble') {
    if (type !== 'change') return;
    updateState((state) => {
      state.settings.topicBubble = target.checked;
    });
    return;
  }

  if (target.dataset.setting === 'hideEvents') {
    if (type !== 'change') return;
    updateState((state) => {
      state.settings.hideEvents = target.checked;
    });
    return;
  }

  if (target.dataset.setting === 'emojiSize') {
    if (type !== 'input' && type !== 'change') return;
    const size = Math.min(60, Math.max(40, Math.round(Number(target.value) || 50)));
    updateState((state) => {
      state.settings.emojiSize = size;
    }, { silent: true });
    applyTheme(getState());
    const valueEl = document.querySelector('[data-emoji-size-value]');
    if (valueEl) valueEl.textContent = `${size} px`;
    return;
  }

  if (target.dataset.setting === 'notifications') {
    if (type !== 'change') return;
    handleNotificationToggle(target.checked);
  }
}

function handleSettingsSubmit(event) {
  const form = event.target;
  if (!(form instanceof HTMLFormElement) || form.id !== 'server-form') return;
  event.preventDefault();
  if (!ui.serverDraft) return;
  const draft = ui.serverDraft;
  const name = String(draft.name || '').trim();
  const host = String(draft.host || '').trim();
  const nick = String(draft.nick || '').trim() || 'Guest';
  const port = Number.parseInt(draft.port, 10);
  if (!name) {
    toast('Indica un nombre para el servidor.', 'error');
    return;
  }
  if (!host) {
    toast('Indica el servidor / host.', 'error');
    return;
  }
  if (!Number.isFinite(port) || port < 1 || port > 65535) {
    toast('El puerto debe estar entre 1 y 65535.', 'error');
    return;
  }
  const payload = {
    ...draft,
    name,
    host,
    port,
    nick,
    channels: String(draft.channels || '').trim(),
    saslUser: String(draft.saslUser || '').trim(),
    saslPass: String(draft.saslPass || ''),
    postCommand: String(draft.postCommand || '').trim(),
    wsUrl: String(draft.wsUrl || '').trim()
  };
  if (draft.id) {
    app.updateServer(draft.id, payload);
    toast(`Servidor «${name}» actualizado.`, 'success');
    render();
  } else {
    app.addServer(payload);
    ui.serverDraft = null;
    toast(`Servidor «${name}» agregado.`, 'success');
    render();
  }
}

function handleAction(element, event) {
  const action = element.dataset.action;
  switch (action) {
    case 'toggle-servers':
      toggleServers();
      break;
    case 'toggle-users':
      toggleUsers();
      break;
    case 'toggle-inbox':
      toggleInbox();
      break;
    case 'toggle-topic':
      ui.topicExpanded = !ui.topicExpanded;
      render();
      break;
    case 'swap-sides':
      swapSides();
      break;
    case 'open-settings':
      openSettings(element.dataset.tab || 'zones');
      break;
    case 'close-settings':
      closeSettings();
      break;
    case 'new-server':
      openSettings('servers', blankServer());
      break;
    case 'server-new':
      openSettings('servers', blankServer());
      break;
    case 'server-cancel':
      ui.serverDraft = null;
      render();
      break;
    case 'server-edit': {
      const id = element.dataset.serverId;
      const server = getState().servers.find((item) => item.id === id);
      if (server) openSettings('servers', { ...server });
      break;
    }
    case 'server-delete': {
      const id = element.dataset.serverId;
      const server = getState().servers.find((item) => item.id === id);
      if (!server) break;
      const accepted = window.confirm(`¿Eliminar el servidor «${server.name}»?`);
      if (!accepted) break;
      if (ui.serverDraft && ui.serverDraft.id === id) ui.serverDraft = null;
      app.deleteServer(id);
      toast(`Servidor «${server.name}» eliminado.`, 'info');
      render();
      break;
    }
    case 'server-connect': {
      const id = element.dataset.serverId;
      if (id) app.connectServer(id);
      break;
    }
    case 'connect-active-server': {
      const id = element.dataset.serverId;
      if (id) app.connectServer(id);
      break;
    }
    case 'upload':
      if (!ui.uploadBusy) els.fileInput.click();
      break;
    case 'emoji':
      toggleEmojiPicker(element);
      break;
    case 'send':
      submitInput();
      break;
    case 'send-en':
      translateAndSend();
      break;
    case 'settings-tab': {
      const tab = element.dataset.settingsTab;
      if (tab) {
        ui.settingsTab = tab;
        ui.resetSettingsScroll = true;
        render();
      }
      break;
    }
    case 'theme-preset':
      applyThemePreset(element.dataset.preset);
      break;
    case 'set-zone-side': {
      const zoneKey = element.dataset.zone;
      const side = element.dataset.side === 'right' ? 'right' : 'left';
      updateState((state) => {
        const zone = state.settings[zoneKey];
        if (zone) {
          zone.side = side;
          if (zone.open && !isMobileViewport() && SIDE_ZONE_KEYS.includes(zoneKey)) {
            closeSameSideZones(state, zoneKey);
          }
        }
      });
      break;
    }
    case 'reset-emoji-size':
      updateState((state) => {
        state.settings.emojiSize = 50;
      });
      break;
    case 'reset-font':
      updateState((state) => {
        state.theme.fontFamily = 'system';
        state.theme.fontSize = 17;
      });
      applyTheme(getState());
      const sizeEl = document.querySelector('[data-theme-font="size"]');
      if (sizeEl) sizeEl.value = '17';
      const valueEl = document.querySelector('[data-font-size-value]');
      if (valueEl) valueEl.textContent = '17 px';
      break;
    case 'test-notification':
      testNotification();
      break;
    default:
      break;
  }
  // Evitar comportamientos por defecto en botones dentro de formularios.
  if (element.tagName === 'BUTTON' && element.type !== 'submit' && event) {
    event.preventDefault();
  }
}

function handleClick(event) {
  const target = event.target;
  if (!(target instanceof Element)) return;

  const emojiButton = target.closest('[data-emoji]');
  if (emojiButton) {
    pickEmoji(emojiButton.dataset.emoji);
    return;
  }

  const emojiCategory = target.closest('[data-emoji-cat]');
  if (emojiCategory) {
    ui.emojiCategory = emojiCategory.dataset.emojiCat;
    ui.emojiQuery = '';
    if (els.emojiSearch) els.emojiSearch.value = '';
    renderEmojiCats();
    renderEmojiGrid();
    return;
  }

  const mobileTab = target.closest('[data-mobile-tab]');
  if (mobileTab) {
    setMobileView(mobileTab.dataset.mobileTab);
    return;
  }

  const actionElement = target.closest('[data-action]');
  if (actionElement) {
    handleAction(actionElement, event);
    return;
  }

  const openServerBtn = target.closest('[data-open-server]');
  if (openServerBtn) {
    const id = openServerBtn.dataset.openServer;
    ui.mobileView = 'chat';
    app.openBuffer(id, '@server');
    autoHideZone('serversZone');
    autoHideZone('emojiZone');
    return;
  }

  const connectBtn = target.closest('[data-connect-server]');
  if (connectBtn) {
    app.connectServer(connectBtn.dataset.connectServer);
    return;
  }

  const disconnectBtn = target.closest('[data-disconnect-server]');
  if (disconnectBtn) {
    app.disconnectServer(disconnectBtn.dataset.disconnectServer);
    return;
  }

  const editServerBtn = target.closest('[data-edit-server]');
  if (editServerBtn) {
    const id = editServerBtn.dataset.editServer;
    const server = getState().servers.find((item) => item.id === id);
    if (server) openSettings('servers', { ...server });
    return;
  }

  const openBufferBtn = target.closest('[data-open-buffer]');
  if (openBufferBtn) {
    const serverId = openBufferBtn.dataset.server;
    const bufferKey = openBufferBtn.dataset.buffer;
    if (serverId && bufferKey) {
      ui.mobileView = 'chat';
      app.openBuffer(serverId, bufferKey);
      autoHideZone('serversZone');
      autoHideZone('emojiZone');
    }
    return;
  }

  const closeBufferBtn = target.closest('[data-close-buffer]');
  if (closeBufferBtn) {
    const serverId = closeBufferBtn.dataset.server;
    const bufferKey = closeBufferBtn.dataset.buffer;
    if (serverId && bufferKey) app.closeBuffer(serverId, bufferKey);
    return;
  }

  const userBtn = target.closest('[data-user]');
  if (userBtn) {
    const nick = userBtn.dataset.user;
    if (nick) {
      ui.mobileView = 'chat';
      app.openQueryWithUser(nick);
      autoHideZone('usersZone');
      autoHideZone('emojiZone');
    }
    return;
  }

  const translateBtn = target.closest('[data-translate-msg]');
  if (translateBtn) {
    translateMessage(translateBtn.dataset.translateMsg);
  }
}

function cacheElements() {
  els.app = $('app');
  els.layout = $('layout');
  els.zoneServers = $('zone-servers');
  els.zoneUsers = $('zone-users');
  els.zoneChat = $('zone-chat');
  els.serverList = $('server-list');
  els.serversFilter = $('servers-filter');
  els.usersList = $('users-list');
  els.usersCount = $('users-count');
  els.usersFilter = $('users-filter');
  els.chatTitle = $('chat-title');
  els.chatSubtitle = $('chat-subtitle');
  els.connectionPill = $('connection-pill');
  els.topicBubble = $('topic-bubble');
  els.topicText = $('topic-text');
  els.topicToggleBtn = $('topic-toggle-btn');
  els.messages = $('messages');
  els.settingsPanel = $('settings-panel');
  els.chatBody = $('chat-body');
  els.inbox = $('inbox');
  els.inboxRestoreWrap = $('inbox-restore-wrap');
  els.messageInput = $('message-input');
  els.inboxActions = $('inbox-actions');
  els.actionsEmpty = els.inboxActions.querySelector('.actions-empty');
  els.actionsTyping = els.inboxActions.querySelector('.actions-typing');
  els.aiBtn = els.inboxActions.querySelector('.ai-btn');
  els.sendBtn = els.inboxActions.querySelector('.send-btn');
  els.uploadBtn = els.inboxActions.querySelector('[data-action="upload"]');
  els.fileInput = $('file-input');
  els.uploadProgress = $('upload-progress');
  els.zoneEmoji = $('zone-emoji');
  els.emojiGrid = $('emoji-grid');
  els.emojiCats = $('emoji-cats');
  els.emojiSearch = $('emoji-search');
  els.toastContainer = $('toast-container');
}

function handleContextMenu(event) {
  const target = event.target;
  if (!(target instanceof Element)) return;
  if (!target.closest('[data-emoji-cat]')) return;
  event.preventDefault();
  resetEmojiToRecent();
  renderEmojiCats();
  renderEmojiGrid();
}

function bindEvents() {
  document.addEventListener('click', handleClick);
  document.addEventListener('contextmenu', handleContextMenu);

  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && (isEmojiZoneVisible() || getState().settings.emojiZone.open)) {
      closeEmojiPicker();
    }
  });

  els.messageInput.addEventListener('input', handleInputChanged);
  els.messageInput.addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      submitInput();
    }
  });
  els.messageInput.addEventListener('paste', (event) => {
    const files = event.clipboardData?.files;
    if (!files || !files.length) return;
    const list = Array.from(files).filter(Boolean);
    if (!list.length) return;
    if (!getState().upload.autoUpload) {
      event.preventDefault();
      toast('La subida automática está desactivada. Actívala en Configuración → Archivos o usa el botón 📎.', 'info');
      return;
    }
    event.preventDefault();
    handleFilesUpload(list);
  });

  els.fileInput.addEventListener('change', () => {
    const files = Array.from(els.fileInput.files || []);
    els.fileInput.value = '';
    if (files.length) handleFilesUpload(files);
  });

  document.addEventListener('keydown', (event) => {
    const target = event.target;
    if (!(target instanceof Element)) return;
    if (target.id === 'message-input') {
      if (event.key !== 'ArrowUp' && event.key !== 'ArrowDown') return;
      const value = target.value;
      const caret = target.selectionEnd ?? value.length;
      if (event.key === 'ArrowUp') {
        const firstNewline = value.indexOf('\n');
        const firstLineEnd = firstNewline === -1 ? value.length : firstNewline;
        if (caret <= firstLineEnd || ui.historyIndex >= 0) {
          event.preventDefault();
          navigateInboxHistory(-1);
        }
      } else {
        const lastLineStart = value.lastIndexOf('\n') + 1;
        if (caret >= lastLineStart || ui.historyIndex >= 0) {
          event.preventDefault();
          navigateInboxHistory(1);
        }
      }
      return;
    }
    if (!target.matches(CLEARABLE_FIELD_SELECTOR)) return;
    if (event.key !== 'ArrowDown') return;
    if (!target.value) return;
    event.preventDefault();
    clearTextBox(target);
  });

  document.addEventListener(
    'wheel',
    (event) => {
      const target = event.target;
      if (!(target instanceof Element)) return;
      if (target.id === 'message-input') {
        if (event.deltaY < 0) {
          if (target.scrollTop <= 1) {
            event.preventDefault();
            navigateInboxHistory(-1);
          }
        } else if (event.deltaY > 0) {
          const pendingDown = target.scrollHeight - target.clientHeight - target.scrollTop > 1;
          if (!pendingDown) {
            event.preventDefault();
            navigateInboxHistory(1);
          }
        }
        return;
      }
      if (!target.matches(CLEARABLE_FIELD_SELECTOR)) return;
      if (event.deltaY <= 0) return;
      if (!target.value) return;
      event.preventDefault();
      clearTextBox(target);
    },
    { passive: false }
  );

  let swipeStart = null;
  const startSwipe = (x, y, target) => {
    if (!(target instanceof Element)) {
      swipeStart = null;
      return;
    }
    if (target.id !== 'message-input') {
      if (!target.matches(CLEARABLE_FIELD_SELECTOR) || !target.value) {
        swipeStart = null;
        return;
      }
    }
    swipeStart = { x, y, target };
  };
  const endSwipe = (x, y) => {
    const start = swipeStart;
    swipeStart = null;
    if (!start || !start.target.isConnected) return;
    const dy = y - start.y;
    const dx = x - start.x;
    if (Math.abs(dy) <= Math.abs(dx)) return;
    if (start.target.id === 'message-input') {
      if (dy <= -24) navigateInboxHistory(-1);
      else if (dy >= 24) navigateInboxHistory(1);
      return;
    }
    if (dy >= 24) clearTextBox(start.target);
  };
  document.addEventListener(
    'touchstart',
    (event) => {
      const touch = event.touches?.[0];
      if (!touch) return;
      startSwipe(touch.clientX, touch.clientY, event.target);
    },
    { passive: true }
  );
  document.addEventListener(
    'touchend',
    (event) => {
      const touch = event.changedTouches?.[0];
      if (!touch) return;
      endSwipe(touch.clientX, touch.clientY);
    },
    { passive: true }
  );
  document.addEventListener('touchcancel', () => {
    swipeStart = null;
  }, { passive: true });
  document.addEventListener('pointerdown', (event) => {
    if (event.button !== undefined && event.button !== 0) return;
    startSwipe(event.clientX, event.clientY, event.target);
  });
  document.addEventListener('pointerup', (event) => {
    if (event.button !== undefined && event.button !== 0) return;
    endSwipe(event.clientX, event.clientY);
  });
  document.addEventListener('pointercancel', () => {
    swipeStart = null;
  });

  if (els.serversFilter) {
    els.serversFilter.addEventListener('input', () => {
      ui.serverFilter = els.serversFilter.value;
      renderServerList(app.getView());
    });
  }

  els.usersFilter.addEventListener('input', () => {
    ui.userFilter = els.usersFilter.value;
    renderUsers(app.getView());
  });

  els.messages.addEventListener('scroll', () => {
    const distance = els.messages.scrollHeight - els.messages.scrollTop - els.messages.clientHeight;
    ui.autoScroll = distance < 80;
  });

  els.settingsPanel.addEventListener('submit', handleSettingsSubmit);
  els.settingsPanel.addEventListener('input', handleSettingsEvent);
  els.settingsPanel.addEventListener('change', handleSettingsEvent);

  if (els.emojiSearch) {
    els.emojiSearch.addEventListener('input', () => {
      ui.emojiQuery = els.emojiSearch.value;
      renderEmojiGrid();
    });
  }

  document.querySelectorAll('.inbox [data-action="emoji"]').forEach((btn) => {
    const enter = () => {
      btn.dataset.emojiHover = '1';
      btn.textContent = '😉';
    };
    const leave = () => {
      delete btn.dataset.emojiHover;
      btn.textContent = '😊';
    };
    btn.addEventListener('pointerenter', enter);
    btn.addEventListener('pointerleave', leave);
    btn.addEventListener('mouseover', enter);
    btn.addEventListener('mouseout', leave);
  });

  subscribe((state, meta) => {
    if (meta?.silent) return;
    render();
  });
}

export function initUI(appInstance) {
  app = appInstance;
  cacheElements();
  renderEmojiCats();
  renderEmojiGrid();
  bindEvents();
  ui.initialized = true;
  getState();
  saveState();
  render();
  return {
    render,
    toast,
    applyTheme: () => applyTheme(getState())
  };
}
