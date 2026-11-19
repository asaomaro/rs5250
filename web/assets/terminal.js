import {draw, point, scrollbarAt} from './terminal-screen.js';

const element = id => document.getElementById(`terminal-${id}`);
const form = element('connect');
const open = element('open');
const close = element('close');
const panel = element('view');
const canvas = element('screen');
const input = element('input');
const text = element('text');
const ack = element('ack');
const status = element('status');
const indicators = element('indicators');
const endpoint = '/api/terminal';
const storageKey = 'ts5250.connection';
const messages = {
  connecting: '接続しています',
  negotiating: '端末を準備しています',
  connected: '接続しました',
  disconnected: '切断しました',
  failed: '接続できませんでした',
  busy: '別の5250端末が接続中です',
  refused: '操作を受け付けられませんでした',
  stale: '画面が更新されました 操作をやり直してください',
  unknown: '操作の結果を確認できませんでした',
  textLimit: '一度に入力できる文字は64文字までです',
};
const keys = new Map(Object.entries({
  ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down',
  Home: 'home', End: 'end', Insert: 'insert', Backspace: 'backspace', Delete: 'delete',
  Escape: 'reset',
}));

let handle = null;
let view = null;
let etag = null;
// Only a host publication, connection change, or an uncertain/AID operation breaks the local input chain.
let epoch = 0;
let requestNumber = 0;
let polling = false;
let busy = false;
let connecting = false;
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
  open.disabled = connecting || handle !== null;
  close.hidden = !handle;
}

function storage(value) {
  try {
    if (value === undefined) return sessionStorage.getItem(storageKey);
    if (value === null) sessionStorage.removeItem(storageKey);
    else sessionStorage.setItem(storageKey, value);
  } catch {}
  return null;
}

function remember(value) {
  handle = value;
  view = null;
  etag = null;
  epoch++;
  requestNumber++;
  cancelPointer();
  composition = null;
  compositionNumber++;
  finishing = false;
  input.value = '';
  input.dataset.composing = 'false';
  input.dataset.masked = 'true';
  panel.hidden = true;
  storage(value);
  controls();
}

function capture() {
  return view && handle ? {handle, epoch, version: view.version} : null;
}

function sameConnection(captured) {
  return captured?.handle === handle && captured.epoch === epoch && view !== null;
}

async function request(method, active, suffix = '', body, tag) {
  const headers = {};
  if (active) headers['X-Ts5250-Connection'] = active;
  if (tag) headers['If-None-Match'] = tag;
  if (body) headers['Content-Type'] = 'application/json';
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 8000);
  try {
    const response = await fetch(endpoint + suffix, {
      method, headers, cache: 'no-store', signal: controller.signal,
      body: body && JSON.stringify(body),
    });
    const value = response.status === 304 ? null : await response.json();
    return {value, ok: response.ok, status: response.status, etag: response.headers.get('ETag')};
  } finally {
    clearTimeout(timeout);
  }
}

function terminalFocus() {
  if (!panel.hidden) input.focus({preventScroll: true});
}

function paint() {
  if (view) draw(canvas, input, text, view, reducedMotion.matches || blinkVisible);
}

function display(snapshot, hostUpdate) {
  switch (snapshot.state) {
    case 'connecting':
      report(messages.connecting);
      return;
    case 'failed':
    case 'closed':
      remember(null);
      report(snapshot.state === 'failed' ? messages.failed : messages.disconnected);
      open.focus();
      return;
    case 'open':
      if (!snapshot.view) {
        if (view) {
          epoch++;
          view = null;
          panel.hidden = true;
        }
        report(messages.negotiating);
        return;
      }
      if (hostUpdate && view?.version !== snapshot.view.version) epoch++;
      const entering = panel.hidden;
      view = snapshot.view;
      input.dataset.masked = String(view.input_masked || composition?.masked === true);
      panel.hidden = false;
      ack.hidden = !view.error_message;
      const active = [
        view.locked && '入力待機中', view.insert && '挿入', view.sysreq && 'システム要求',
        view.error_message && 'エラー表示中', view.message_waiting && 'メッセージあり',
      ].filter(Boolean).join('　');
      if (indicators.textContent !== active) indicators.textContent = active;
      paint();
      if (entering) {
        report(messages.connected);
        terminalFocus();
      }
      break;
  }
}

async function refresh() {
  if (polling || busy || !handle || close.disabled) return;
  polling = true;
  const active = handle;
  const observedRequest = requestNumber;
  try {
    const result = await request('GET', active, '', undefined, etag);
    if (handle !== active || observedRequest !== requestNumber) return;
    if (result.status === 404) {
      remember(null);
      report(messages.disconnected);
    } else if (result.ok) {
      etag = result.etag;
      display(result.value, true);
    }
  } catch {
    if (handle === active && observedRequest === requestNumber) report(messages.unknown);
  } finally {
    polling = false;
  }
}

async function apply(action, captured, exact = false) {
  if (!sameConnection(captured) || (exact && captured.version !== view.version)) return null;
  const result = await request('POST', captured.handle, '/input', {version: view.version, action});
  if (handle !== captured.handle || close.disabled) return null;
  if (!result.ok || result.value.outcome !== 'accepted' || result.value.aid !== 'none') {
    epoch++;
  }
  etag = null;
  if (!result.ok) {
    report(result.value.error === 'STALE_DISPLAY' ? messages.stale : messages.refused);
    return null;
  }
  if (result.value.next) display(result.value.next, false);
  else epoch++;
  if (result.value.outcome !== 'accepted') {
    report(result.value.outcome === 'stale' ? messages.stale : messages.refused);
    return null;
  }
  return result.value.next ? capture() : null;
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
  void refresh();
}

function act(action, captured = capture(), exact = false) {
  return enqueue(() => apply(action, captured, exact));
}

function type(textValue, captured, exact) {
  if (!textValue) return;
  if (Array.from(textValue).length > 64) {
    report(messages.textLimit);
    return;
  }
  void act({type: 'text', text: textValue}, captured, exact);
}

form.addEventListener('submit', async event => {
  event.preventDefault();
  if (connecting || handle) return;
  connecting = true;
  controls();
  report(messages.connecting);
  const data = new FormData(form);
  try {
    const result = await request('POST', null, '', {
      host: data.get('host').trim(), port: Number(data.get('port')), ccsid: Number(data.get('ccsid')),
      size: data.get('size'), profile: data.get('profile'),
    });
    if (result.ok) {
      remember(result.value.handle);
      void refresh();
    } else {
      report(result.value.error === 'BUSY' ? messages.busy : messages.failed);
    }
  } catch {
    report(messages.failed);
  } finally {
    connecting = false;
    controls();
  }
});

close.addEventListener('click', async () => {
  const active = handle;
  if (!active || close.disabled) return;
  close.disabled = true;
  epoch++;
  requestNumber++;
  try {
    const result = await request('DELETE', active);
    if (handle !== active) return;
    if (result.ok || result.status === 404) {
      remember(null);
      report(messages.disconnected);
      open.focus();
    } else {
      report(messages.unknown);
    }
  } catch {
    report(messages.unknown);
  } finally {
    close.disabled = false;
  }
});

element('focus').addEventListener('click', terminalFocus);
ack.addEventListener('click', () => {
  void act({type: 'acknowledge'});
  terminalFocus();
});

input.addEventListener('compositionstart', () => {
  const source = capture();
  // The typing position can change while a key receipt is still pending.
  const masked = busy || (view?.input_masked ?? true);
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

input.addEventListener('keydown', event => {
  if (event.isComposing || input.dataset.composing === 'true' || finishing || event.keyCode === 229) return;
  if (event.ctrlKey && event.key === 'F6') {
    event.preventDefault();
    (handle ? close : open).focus();
    return;
  }
  if (event.ctrlKey || event.altKey || event.metaKey || !view) return;
  let operation;
  if (event.key === 'Tab') operation = {type: 'key', key: event.shiftKey ? 'back_tab' : 'tab'};
  else if (keys.has(event.key)) operation = {type: 'key', key: keys.get(event.key)};
  else if (event.key === 'Enter' || event.key === 'PageUp' || event.key === 'PageDown') {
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
  if (!view) return;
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
  if (handle) {
    void fetch(endpoint, {method: 'DELETE', keepalive: true, headers: {'X-Ts5250-Connection': handle}}).catch(() => {});
  }
});

const existing = storage();
if (existing) remember(existing);
controls();
void refresh();
setInterval(refresh, 160);
setInterval(() => {
  if (!reducedMotion.matches && view?.cells.some(cell => (cell[3] & 4) !== 0)) {
    blinkVisible = !blinkVisible;
    paint();
  }
}, 500);
