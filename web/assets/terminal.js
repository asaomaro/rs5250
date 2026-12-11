import {draw, drawSaved, hasBlink, point, scrollbarAt} from './terminal-screen.js';
import {applicationRequest, observeAccess, refreshAccess} from './app.js';
import {printerStatus, renderPrinter, resetPrinter} from './printer.js';

const element = id => document.getElementById(`terminal-${id}`);
const form = element('connect');
const open = element('open');
const savedForm = element('saved');
const savedOpen = element('open-saved');
const selection = element('selection');
const close = element('close');
const panel = element('view');
const canvas = element('screen');
const input = element('input');
const text = element('text');
const ack = element('ack');
const status = element('status');
const indicators = element('indicators');
const dimensions = element('resize');
const rows = element('rows');
const columns = element('columns');
const associatedPrinter = element('associated-printer');
const returnFromPrinter = element('return-from-printer');
const storageKey = 'ts5250.connection';
const protocols = {
  display: '5250端末',
  tn3270: 'TN3270',
  vt: 'VT',
  printer: 'プリンター',
};
const messages = {
  connecting: '接続しています',
  negotiating: '端末を準備しています',
  connected: '接続しました',
  disconnected: '切断しました',
  failed: '接続できませんでした',
  busy: '端末の操作枠が使用中です',
  refused: '操作を受け付けられませんでした',
  stale: '画面が更新されました 操作をやり直してください',
  unknown: '操作の結果を確認できませんでした',
  aidUnknown: 'AIDが届いたか確認できません ホストの状態を確認してください',
  aidUnsent: 'AIDは送信されていません',
  aidFlushed: 'AIDを送信しました 画面更新を確認できません',
  inputUnknown: '入力が届いたか確認できません ホストの状態を確認してください',
  tls: 'ホストのTLSを確認できませんでした',
  negotiation: '端末の交渉を完了できませんでした',
  protocol: 'ホストの応答を処理できませんでした',
  communication: 'ホストとの通信を継続できませんでした',
  associated_printer: '関連プリンターを準備できませんでした',
  associatedPrinterClosed: '関連プリンターの接続を確認できませんでした',
  associatedPrinterFailed: '関連プリンターを準備できなかったため表示端末のみで接続しました',
  associatedPrinterTimeout: '関連プリンターの待機が期限切れになったため表示端末のみで接続しました',
  sizeLimit: '行数と列数の積を65,536以下にしてください',
  textLimit: '一度に入力できる文字は64文字までです',
  choicesFailed: '保存した接続先を確認できませんでした',
  noChoices: '保存した接続先がありません',
};
const keys = new Map(Object.entries({
  ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down',
  Home: 'home', End: 'end', Insert: 'insert', Backspace: 'backspace', Delete: 'delete',
  Escape: 'reset',
}));
const vtKeys = new Map([
  ...keys, ['Escape', 'escape'], ['Tab', 'tab'], ['Enter', 'enter'],
  ['PageUp', 'page_up'], ['PageDown', 'page_down'],
]);

let handle = null;
let transport = null;
let access = null;
let accessRevision = 0;
const saved = new Map();
let view = null;
let protocol = 'tn5250';
let deliveryWarning = null;
let etag = null;
// Only a host publication, connection change, or an uncertain/AID operation breaks the local input chain.
let epoch = 0;
let requestNumber = 0;
let polling = false;
let busy = false;
let connecting = false;
let printerLink = null;
let printerLinkAbsent = false;
let printerPaneOpen = false;
let printerLinkRevision = 0;
let printerPolling = false;
let composition = null;
let compositionNumber = 0;
let finishing = false;
let gesture = null;
let pointerEpoch = 0;
const queue = [];
let blinkVisible = true;
const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)');

function report(message) {
  if (status.textContent !== message) status.textContent = message;
}

function controls() {
  open.disabled = access?.mode !== 'local' || connecting || handle !== null;
  savedOpen.disabled = connecting || handle !== null || !saved.has(selection.value);
  close.hidden = !handle;
  associatedPrinter.disabled = busy || close.disabled;
}

function storage(value) {
  try {
    if (value === undefined) return sessionStorage.getItem(storageKey);
    if (value === null) sessionStorage.removeItem(storageKey);
    else sessionStorage.setItem(storageKey, value);
  } catch {}
  return null;
}

function clearPresentation() {
  view = null;
  printerLinkAbsent = false;
  clearPrinterLink();
  protocol = 'tn5250';
  cancelPointer();
  composition = null;
  compositionNumber++;
  finishing = false;
  input.value = '';
  input.dataset.composing = 'false';
  input.dataset.masked = 'true';
  panel.hidden = true;
  dimensions.hidden = true;
  delete panel.dataset.protocol;
  text.textContent = '';
  indicators.textContent = '';
  canvas.width = canvas.width;
}

function remember(value, kind = transport) {
  handle = value;
  transport = value ? kind : null;
  etag = null;
  deliveryWarning = null;
  epoch++;
  requestNumber++;
  clearPresentation();
  resetPrinter();
  if (kind === 'direct') storage(value);
  controls();
}

function capture() {
  return view && handle && !printerPaneOpen
    ? {handle, transport, protocol, epoch, version: view.version, inputVersion: view.input_version}
    : null;
}

function sameConnection(captured) {
  return captured?.handle === handle && captured.protocol === protocol && captured.epoch === epoch
    && view !== null && !printerPaneOpen;
}

function target(kind, active, suffix) {
  if (kind === 'saved') return '/api/terminals' + (active ? '/' + encodeURIComponent(active) : '') + suffix;
  if (kind === 'printer') return '/api/printers' + (active ? '/' + encodeURIComponent(active) : '') + suffix;
  return '/api/terminal' + suffix;
}

async function request(method, kind, active, suffix = '', body, tag) {
  const headers = {};
  if (active && kind === 'direct') headers['X-Ts5250-Connection'] = active;
  if (tag) headers['If-None-Match'] = tag;
  if (body) headers['Content-Type'] = 'application/json';
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 8000);
  try {
    const response = await fetch(target(kind, active, suffix), {
      method, headers, credentials: 'same-origin', cache: 'no-store', signal: controller.signal,
      body: body && JSON.stringify(body),
    });
    const value = response.status === 304 ? null : await response.json();
    return {value, ok: response.ok, status: response.status, etag: response.headers.get('ETag')};
  } finally {
    clearTimeout(timeout);
  }
}

function focusConnection() {
  if (handle && !close.hidden) close.focus();
  else if (!savedForm.hidden) selection.focus();
  else if (!form.hidden) open.focus();
}

function accessRevoked(reload = true) {
  ++accessRevision;
  remember(null);
  saved.clear();
  selection.replaceChildren();
  savedForm.hidden = true;
  controls();
  report(messages.disconnected);
  void refreshAccess(reload);
}

function permissionLost(result, kind) {
  return kind !== 'direct' && (result.status === 401 || result.status === 403);
}

function terminalFocus() {
  if (!panel.hidden) input.focus({preventScroll: true});
}

function closeLinkedPrinter(restoreFocus) {
  if (!printerPaneOpen) return;
  printerLinkRevision++;
  printerPaneOpen = false;
  returnFromPrinter.hidden = true;
  resetPrinter();
  panel.hidden = view === null;
  if (view) paint();
  if (restoreFocus) terminalFocus();
}

function clearPrinterLink(restoreFocus = false) {
  printerLinkRevision++;
  printerLink = null;
  associatedPrinter.hidden = true;
  closeLinkedPrinter(restoreFocus);
}

function losePrinterLink() {
  const wasOpen = printerPaneOpen;
  clearPrinterLink(wasOpen);
  if (wasOpen) report(messages.associatedPrinterClosed);
  // A replacement grant can keep the display while losing access to its related reports.
  void refresh();
}

/** The saved display stays connected and continues receiving host updates while reports are open. */
async function refreshPrinterLink() {
  if (printerPolling || printerLinkAbsent || close.disabled || !handle || !view
      || transport !== 'saved' || protocol !== 'tn5250') return;
  printerPolling = true;
  const active = handle;
  const revision = printerLinkRevision;
  const sameProbe = () => active === handle && revision === printerLinkRevision && !close.disabled;
  try {
    const link = await request('GET', 'saved', active, '/printer');
    if (!sameProbe()) return;
    if (link.ok && ['none', 'device', 'unavailable'].includes(link.value.state)) printerLinkAbsent = true;
    if (!link.ok || link.value.state !== 'ready') {
      const reason = link.ok && link.value.state === 'unavailable' ? link.value.reason : null;
      losePrinterLink();
      if (reason === 'failed') report(messages.associatedPrinterFailed);
      else if (reason === 'timeout') report(messages.associatedPrinterTimeout);
      return;
    }
    if (printerLink && printerLink !== link.value.handle) closeLinkedPrinter(true);
    printerLink = link.value.handle;
    associatedPrinter.hidden = false;
    if (!printerPaneOpen) return;
    const result = await request('GET', 'printer', printerLink);
    if (!sameProbe()) return;
    if (!result.ok || ['closing', 'closed', 'failed'].includes(result.value.state)) { losePrinterLink(); return; }
    renderPrinter(printerLink, result.value, losePrinterLink);
    report(printerStatus(result.value));
  } catch {
    if (sameProbe()) losePrinterLink();
  } finally {
    printerPolling = false;
  }
}

associatedPrinter.addEventListener('click', () => {
  // A submitted key must finish updating its last terminal snapshot before switching panes.
  if (!printerLink || printerPaneOpen || !view || busy || close.disabled) return;
  printerLinkRevision++;
  epoch++;
  cancelPointer();
  composition = null;
  compositionNumber++;
  finishing = false;
  input.value = '';
  input.dataset.composing = 'false';
  printerPaneOpen = true;
  panel.hidden = true;
  returnFromPrinter.hidden = false;
  renderPrinter(printerLink, {jobs: []}, losePrinterLink);
  void refreshPrinterLink();
});

returnFromPrinter.addEventListener('click', () => {
  closeLinkedPrinter(true);
  report(messages.connected);
});

function paint() {
  if (view) {
    const render = protocol === 'tn5250' ? draw : drawSaved;
    render(canvas, input, text, view, reducedMotion.matches || blinkVisible);
  }
}

function display(snapshot, hostUpdate) {
  switch (snapshot.state) {
    case 'connecting':
      report(messages.connecting);
      return;
    case 'failed':
    case 'closed': {
      const message = snapshot.state === 'failed' ? (messages[snapshot.reason] ?? messages.failed) : messages.disconnected;
      const warning = deliveryWarning;
      remember(null);
      report(warning ? `${message}　${warning}` : message);
      focusConnection();
      return;
    }
    case 'open':
      if (!snapshot.view) {
        if (view) {
          epoch++;
          clearPresentation();
        }
        report(messages.negotiating);
        return;
      }
      const nextProtocol = snapshot.protocol ?? 'tn5250';
      if (view && (nextProtocol !== protocol || (nextProtocol === 'vt'
        ? view.input_version !== snapshot.view.input_version
        : hostUpdate && view.version !== snapshot.view.version))) epoch++;
      const entering = panel.hidden && !printerPaneOpen;
      const resized = view?.rows !== snapshot.view.rows || view?.cols !== snapshot.view.cols;
      protocol = nextProtocol;
      view = snapshot.view;
      panel.dataset.protocol = protocol;
      dimensions.hidden = protocol !== 'vt';
      if (!dimensions.hidden && resized) {
        rows.value = view.rows;
        columns.value = view.cols;
      }
      input.dataset.masked = String(view.input_masked || composition?.masked === true);
      panel.hidden = printerPaneOpen;
      ack.hidden = protocol !== 'tn5250' || !view.error_message;
      const active = [
        view.locked && '入力待機中', view.insert && '挿入', view.sysreq && 'システム要求',
        view.error_message && 'エラー表示中', view.message_waiting && 'メッセージあり',
      ].filter(Boolean).join('　');
      if (indicators.textContent !== active) indicators.textContent = active;
      paint();
      if (entering) {
        report(messages.connected);
        terminalFocus();
        void refreshPrinterLink();
      }
      break;
  }
}

async function refresh() {
  if (polling || busy || !handle || close.disabled) return;
  polling = true;
  const active = handle;
  const kind = transport;
  const observedRequest = requestNumber;
  try {
    const result = await request('GET', kind, active, '', undefined, etag);
    if (handle !== active || observedRequest !== requestNumber) return;
    if (permissionLost(result, kind)) {
      accessRevoked();
    } else if (result.status === 404) {
      display({state: 'closed'}, true);
    } else if (result.ok) {
      etag = result.etag;
      if (kind === 'printer') {
        const snapshot = result.value;
        const message = printerStatus(snapshot);
        if (snapshot.state === 'closed' || snapshot.state === 'failed') {
          remember(null);
          focusConnection();
        } else {
          renderPrinter(active, snapshot, accessRevoked);
        }
        report(message);
      } else {
        display(result.value, true);
      }
    }
  } catch {
    if (handle === active && observedRequest === requestNumber) report(messages.unknown);
  } finally {
    polling = false;
  }
}

async function apply(action, captured, exact = false) {
  if (!sameConnection(captured)) return null;
  const stream = captured.protocol === 'vt' && action.type !== 'resize';
  if (stream ? captured.inputVersion !== view.input_version : exact && captured.version !== view.version) return null;
  const version = stream ? captured.inputVersion : view.version;
  const result = await request('POST', captured.transport, captured.handle, '/input', {version, action});
  if (handle !== captured.handle || close.disabled) return null;
  if (permissionLost(result, captured.transport)) {
    accessRevoked();
    return null;
  }
  if (!result.ok || result.value.outcome !== 'accepted' || (!stream && result.value.aid !== 'none')) {
    epoch++;
  }
  etag = null;
  if (!result.ok) {
    report(result.value.error === 'STALE_DISPLAY' ? messages.stale
      : result.value.error === 'BUSY' ? messages.busy : messages.refused);
    return null;
  }
  if (result.value.next) display(result.value.next, false);
  else if (!stream) epoch++;
  if (result.value.outcome !== 'accepted') {
    const {aid, outcome} = result.value;
    if (aid === 'unknown') {
      deliveryWarning = stream || action.type === 'resize' ? messages.inputUnknown : messages.aidUnknown;
      report(deliveryWarning);
    } else if (aid === 'flushed') report(messages.aidFlushed);
    else if (outcome === 'interrupted' && action.type === 'aid') report(messages.aidUnsent);
    else report(outcome === 'stale' ? messages.stale : messages.refused);
    return null;
  }
  return result.value.next || stream ? capture() : null;
}

/** A queued key may advance only along successful local receipts, never across a newer host view. */
function enqueue(operation) {
  if (queue.length >= 48) {
    report(messages.busy);
    return Promise.resolve(null);
  }
  return new Promise(resolve => {
    queue.push({operation, resolve});
    void drain();
  });
}

async function drain() {
  if (busy) return;
  busy = true;
  controls();
  requestNumber++;
  while (queue.length) {
    const {operation, resolve} = queue.shift();
    try {
      resolve(await operation());
    } catch {
      epoch++;
      etag = null;
      report(messages.unknown);
      resolve(null);
    }
  }
  busy = false;
  controls();
  void refresh();
}

function act(action, captured = capture(), exact = false) {
  return enqueue(() => apply(action, captured, exact));
}

function type(textValue, captured, exact) {
  if (!textValue) return;
  if (captured?.protocol !== 'vt' && Array.from(textValue).length > 64) {
    report(messages.textLimit);
    return;
  }
  void act({type: 'text', text: textValue}, captured, exact);
}

async function connect(kind, body) {
  if (connecting || handle) return;
  const revision = accessRevision;
  connecting = true;
  controls();
  report(messages.connecting);
  try {
    const result = await request('POST', kind, null, '', body);
    if (revision !== accessRevision) return;
    if (result.ok) {
      remember(result.value.handle, kind);
      void refresh();
    } else if (permissionLost(result, kind)) {
      accessRevoked();
    } else {
      report(result.value.error === 'BUSY' ? messages.busy
        : result.value.code === 'PRINTER_BUSY' ? result.value.message : messages.failed);
    }
  } catch {
    if (revision === accessRevision) report(messages.failed);
  } finally {
    connecting = false;
    controls();
  }
}

form.addEventListener('submit', event => {
  event.preventDefault();
  if (access?.mode !== 'local') return;
  const data = new FormData(form);
  void connect('direct', {
    host: data.get('host').trim(), port: Number(data.get('port')), ccsid: Number(data.get('ccsid')),
    size: data.get('size'), profile: data.get('profile'),
  });
});

savedForm.addEventListener('submit', event => {
  event.preventDefault();
  const choice = saved.get(selection.value);
  if (choice) void connect(choice.kind === 'printer' ? 'printer' : 'saved', choice.request);
});

selection.addEventListener('change', controls);

close.addEventListener('click', async () => {
  const active = handle;
  const kind = transport;
  if (!active || close.disabled) return;
  close.disabled = true;
  controls();
  epoch++;
  requestNumber++;
  clearPrinterLink();
  if (kind === 'printer') resetPrinter();
  try {
    const result = await request('DELETE', kind, active);
    if (handle !== active) return;
    if (result.ok || result.status === 404) {
      let message = messages.disconnected;
      if (kind === 'printer' && result.ok) {
        try {
          const terminal = await request('GET', kind, active);
          if (handle !== active) return;
          if (permissionLost(terminal, kind)) {
            accessRevoked();
            return;
          }
          if (terminal.ok) message = printerStatus(terminal.value);
        } catch {}
      }
      remember(null);
      report(message);
      focusConnection();
    } else if (permissionLost(result, kind)) {
      accessRevoked();
    } else {
      report(messages.unknown);
    }
  } catch {
    report(messages.unknown);
  } finally {
    close.disabled = false;
    controls();
  }
});

element('focus').addEventListener('click', terminalFocus);
ack.addEventListener('click', () => {
  void act({type: 'acknowledge'});
  terminalFocus();
});

dimensions.addEventListener('submit', event => {
  event.preventDefault();
  if (protocol !== 'vt' || !view) return;
  if (rows.valueAsNumber * columns.valueAsNumber > 65_536) {
    report(messages.sizeLimit);
    return;
  }
  void act({type: 'resize', rows: rows.valueAsNumber, columns: columns.valueAsNumber}, capture(), true);
});

input.addEventListener('compositionstart', () => {
  const source = capture();
  // The typing position can change while a key receipt is still pending.
  const masked = (protocol !== 'vt' && busy) || (view?.input_masked ?? true);
  composition = source ? {...source, masked} : null;
  input.dataset.masked = String(masked);
  compositionNumber++;
  input.dataset.composing = 'true';
  paint();
});
input.addEventListener('compositionend', event => {
  const started = composition;
  const finished = compositionNumber;
  composition = null;
  finishing = true;
  input.dataset.composing = 'false';
  input.dataset.masked = String(view?.input_masked ?? true);
  input.value = '';
  paint();
  // Engines can emit the final input event on either side of compositionend.
  setTimeout(() => {
    if (finished !== compositionNumber) return;
    finishing = false;
    input.value = '';
    if (started) type(event.data, started, true);
  }, 0);
});
input.addEventListener('input', event => {
  if (event.isComposing || input.dataset.composing === 'true' || finishing) return;
  const typed = input.value;
  input.value = '';
  type(typed, capture(), false);
});

input.addEventListener('paste', event => {
  if (protocol !== 'vt' || !view) return;
  event.preventDefault();
  const pasted = event.clipboardData?.getData('text/plain');
  if (pasted) void act({type: 'paste', text: pasted});
});

function vtKey(event) {
  const key = event.key;
  if (event.ctrlKey && key.toLowerCase() === 'v') return null;
  const named = vtKeys.get(key);
  if (named) return named;
  if (/^F([1-9]|1[0-9]|20)$/.test(key)) return key;
  return event.ctrlKey && /^[a-zA-Z@\[\\\]\^_? ]$/.test(key) ? key : null;
}

input.addEventListener('keydown', event => {
  if (event.isComposing || input.dataset.composing === 'true' || finishing || event.keyCode === 229) return;
  if (event.ctrlKey && event.key === 'F6') {
    event.preventDefault();
    focusConnection();
    return;
  }
  if (event.metaKey || !view) return;
  if (protocol === 'vt') {
    const key = vtKey(event);
    if (key !== null) {
      event.preventDefault();
      void act({type: 'key', key, modifiers: {
        shift: event.shiftKey, alt: event.altKey, control: event.ctrlKey,
      }});
    }
    return;
  }
  if (event.ctrlKey || event.altKey) return;
  let operation;
  if (event.key === 'Tab') operation = {type: 'key', key: event.shiftKey ? 'back_tab' : 'tab'};
  else if (keys.has(event.key) && (protocol === 'tn5250' || !['End', 'Escape'].includes(event.key))) {
    operation = {type: 'key', key: keys.get(event.key)};
  } else if (event.key === 'Enter' || (protocol === 'tn5250' && ['PageUp', 'PageDown'].includes(event.key))) {
    operation = {type: 'aid', key: event.key};
  } else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(event.key)) {
    const n = Number(event.key.slice(1));
    operation = {type: 'aid', key: event.shiftKey && n <= 12 ? `F${n + 12}` : event.key};
  }
  if (operation) {
    event.preventDefault();
    void act(operation);
  }
});

const buttons = ['left', 'middle', 'right'];

function cancelPointer() {
  gesture = null;
  pointerEpoch++;
}

canvas.addEventListener('pointerdown', event => {
  if (!view || !buttons[event.button] || (gesture && !gesture.released)) return;
  const location = point(canvas, view, event);
  if (!location) return;
  event.preventDefault();
  terminalFocus();
  if (protocol !== 'tn5250') {
    if (protocol === 'tn3270' && event.button === 0) {
      void act({type: 'cursor', ...location}, capture(), true);
    }
    return;
  }
  const captured = capture();
  const button = buttons[event.button];
  const held = {pointerId: event.pointerId, button, moved: false, released: false,
    epoch: pointerEpoch, shifted: event.shiftKey, band: scrollbarAt(view, location)};
  gesture = held;
  canvas.setPointerCapture(event.pointerId);
  held.press = enqueue(() => held.epoch === pointerEpoch
    ? apply({type: 'pointer', phase: 'press', button, shifted: held.shifted, ...location}, captured)
    : null);
});

// WebViews may report motion against the surrounding page even after setting pointer capture.
window.addEventListener('pointermove', event => {
  if (view && gesture?.pointerId === event.pointerId && !gesture.released &&
      !point(canvas, view, event)) cancelPointer();
}, true);

window.addEventListener('pointerup', event => {
  const pending = gesture;
  if (!view || !pending || pending.pointerId !== event.pointerId) return;
  pending.released = true;
  const location = point(canvas, view, event);
  if (!location) {
    cancelPointer();
    return;
  }
  const band = pending.band;
  if (!band?.bar.cells[band.offset].drag || pending.button !== 'left' || pending.shifted) return;
  const at = location.row * view.cols + location.column;
  // Drop location may fold onto the next physical row. It need not be a clickable cell.
  const target = band.bar.cells.findIndex(cell => cell?.at === at);
  pending.moved = true;
  if (target === -1) return;
  void enqueue(async () => {
    const pressed = await pending.press;
    if (pending.epoch !== pointerEpoch) return null;
    return apply({type: 'scrollbar_drag', bar: band.index, attached: band.attached,
      from: band.offset, to: target}, pressed, true);
  });
}, true);

function release(event) {
  const pending = gesture;
  gesture = null;
  if (!view || !pending || pending.button !== buttons[event.button] || pending.moved) return;
  const location = point(canvas, view, event);
  if (!location) return;
  terminalFocus();
  void enqueue(async () => {
    const pressed = await pending.press;
    if (pending.epoch !== pointerEpoch) return null;
    return apply({type: 'pointer', phase: event.detail === 2 ? 'double_click' : 'click',
      button: pending.button, shifted: pending.shifted, ...location}, pressed, true);
  });
}
canvas.addEventListener('click', release);
canvas.addEventListener('auxclick', release);
canvas.addEventListener('contextmenu', event => event.preventDefault());
canvas.addEventListener('pointercancel', cancelPointer);
canvas.addEventListener('wheel', event => {
  if (!view || protocol !== 'tn5250') return;
  const location = point(canvas, view, event);
  const entry = location && scrollbarAt(view, location);
  if (!entry || event.deltaY === 0) return;
  event.preventDefault();
  const cells = entry.bar.cells;
  const offset = event.deltaY < 0
    ? cells.findIndex(cell => cell?.click) : cells.findLastIndex(cell => cell?.click);
  void act(entry.attached ? {type: 'scroll_choice', field: entry.index, row: offset}
    : {type: 'scrollbar_click', bar: entry.index, offset});
}, {passive: false});
window.addEventListener('blur', cancelPointer);
window.addEventListener('resize', paint);
window.addEventListener('pagehide', () => {
  if (!handle) return;
  clearPrinterLink();
  if (transport === 'printer') resetPrinter();
  const headers = transport === 'direct' ? {'X-Ts5250-Connection': handle} : undefined;
  void fetch(target(transport, handle, ''), {method: 'DELETE', keepalive: true, headers}).catch(() => {});
});

async function loadSaved(value, revision) {
  const local = value.mode === 'local';
  const scopes = local || value.user?.role === 'administrator' ? ['personal', 'shared'] : ['personal'];
  try {
    const responses = await Promise.all(scopes.map(scope => applicationRequest('/api/settings?scope=' + scope)));
    if (accessRevision !== revision) return;
    if (responses.some(result => permissionLost(result, 'saved'))) {
      accessRevoked(false);
      return;
    }
    if (local && responses.every(result => result.status === 404)) return;
    if (responses.some(result => !result.ok)) throw new Error('settings');
    for (const [index, scope] of scopes.entries()) {
      for (const item of responses[index].value.configuration.sessions) {
        const name = protocols[item.kind];
        if (!name) continue;
        const key = scope + ':' + item.id;
        saved.set(key, {kind: item.kind, request: {session: item.id, selection: {scope}}});
        const option = document.createElement('option');
        option.value = key;
        const visibility = scopes.length > 1 ? (scope === 'shared' ? '・共有' : '・個人') : '';
        option.textContent = `${item.label}（${name}${visibility}）`;
        selection.append(option);
      }
    }
    savedForm.hidden = saved.size === 0;
    if (!local && saved.size === 0) report(messages.noChoices);
    if (!local && saved.size && document.activeElement === document.body) selection.focus();
    controls();
  } catch {
    if (accessRevision === revision && !local) report(messages.choicesFailed);
  }
}

observeAccess(value => {
  const revision = ++accessRevision;
  access = value;
  remember(null);
  saved.clear();
  selection.replaceChildren();
  savedForm.hidden = true;
  form.hidden = value.mode !== 'local';
  report('');
  if (value.mode === 'local') {
    const existing = storage();
    if (existing) remember(existing, 'direct');
  }
  controls();
  if (value.user) void loadSaved(value, revision);
  void refresh();
});
controls();
setInterval(refresh, 160);
setInterval(refreshPrinterLink, 400);
setInterval(() => {
  if (view && !reducedMotion.matches && hasBlink(view, protocol)) {
    blinkVisible = !blinkVisible;
    paint();
  }
}, 500);
