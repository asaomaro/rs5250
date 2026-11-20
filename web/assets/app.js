const messages = Object.freeze({
  healthy: 'サーバーが稼働しています',
  unavailable: 'サーバーの状態を確認できませんでした',
  accessUnavailable: '利用方式を確認できませんでした',
  direct: '接続先を入力して5250端末を開きます',
  signin: 'サインインすると保存した接続先を選べます',
  saved: '保存した接続先を選択してください',
  signinFailed: 'サインインできませんでした',
  logoutFailed: 'ログアウトを確認できませんでした',
  administrator: '管理者',
  user: '一般利用者',
});
const root = document.getElementById('foundation');
const status = document.getElementById('foundation-status');
const theme = document.getElementById('theme');
const note = document.getElementById('foundation-note');
const signin = document.getElementById('account-signin');
const signinButton = document.getElementById('account-submit');
const passwordInput = document.getElementById('account-password');
const member = document.getElementById('account-member');
const identity = document.getElementById('account-identity');
const logout = document.getElementById('account-logout');
const accessStatus = document.getElementById('account-status');
const observers = new Set();
let currentAccess = null;
let accessRequest = 0;
let submitting = false;

/** Theme is an explicit choice for this page; startup never reads old browser storage. */
theme.addEventListener('change', () => {
  if (['system', 'light', 'dark'].includes(theme.value)) {
    document.documentElement.dataset.theme = theme.value;
  }
});

/** Only the owned same-origin health endpoint decides server readiness. */
async function initialize() {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 3000);
  try {
    const response = await fetch('/healthz', {signal: controller.signal, cache: 'no-store'});
    const health = await response.json();
    if (!response.ok || !health || typeof health !== 'object' || Array.isArray(health) ||
        Object.keys(health).length !== 1 || health.status !== 'ok') throw new Error('health');
    status.textContent = messages.healthy;
    root.dataset.ready = 'true';
  } catch {
    status.textContent = messages.unavailable;
    root.dataset.ready = 'false';
  } finally {
    clearTimeout(timeout);
  }
}
initialize();

/** Application credentials remain browser-managed and every request targets this origin. */
export async function applicationRequest(path, method = 'GET', body) {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 8000);
  try {
    const response = await fetch(path, {
      method, credentials: 'same-origin', cache: 'no-store', signal: controller.signal,
      headers: body ? {'Content-Type': 'application/json'} : undefined,
      body: body ? JSON.stringify(body) : undefined,
    });
    return {status: response.status, ok: response.ok,
      value: response.status === 204 ? null : await response.json()};
  } finally {
    clearTimeout(timeout);
  }
}

function accessMessage(value) {
  accessStatus.textContent = value;
  accessStatus.hidden = value === '';
}

function publishAccess(value, force = false) {
  const {mode, user} = value ?? {};
  const managed = mode === 'accounts';
  if ((!managed && (mode !== 'local' || user?.role !== 'local')) ||
      (managed && user !== null && (!user || typeof user.id !== 'string' ||
        !['administrator', 'user'].includes(user.role)))) {
    throw new Error('access');
  }
  const previous = currentAccess;
  currentAccess = value;
  root.dataset.access = mode;
  root.dataset.role = user?.role ?? 'guest';
  note.textContent = !managed ? messages.direct : user ? messages.saved : messages.signin;
  signin.hidden = !managed || Boolean(user);
  member.hidden = !managed || !user;
  identity.textContent = managed && user ? `${user.id}（${messages[user.role]}）` : '';
  if (managed && !user && previous?.user !== null) {
    signin.reset();
    document.getElementById('account-id').focus();
  }
  if (force || mode !== previous?.mode || user?.id !== previous?.user?.id || user?.role !== previous?.user?.role) {
    for (const observe of observers) observe(value);
  }
}

export function observeAccess(callback) {
  observers.add(callback);
  if (currentAccess) callback(currentAccess);
}

export async function refreshAccess(force = false) {
  if (submitting) return;
  const request = ++accessRequest;
  try {
    const result = await applicationRequest('/api/access');
    if (!result.ok) throw new Error('access');
    if (request === accessRequest) {
      accessMessage('');
      publishAccess(result.value, force);
    }
  } catch {
    if (request === accessRequest) accessMessage(messages.accessUnavailable);
  }
}

signin.addEventListener('submit', async event => {
  event.preventDefault();
  if (submitting || signin.hidden) return;
  const request = ++accessRequest;
  submitting = true;
  signinButton.disabled = true;
  accessMessage('');
  const id = new FormData(signin).get('id');
  const password = passwordInput.value;
  passwordInput.value = '';
  try {
    const result = await applicationRequest('/api/access/sessions', 'POST', {id, password});
    if (!result.ok) throw new Error('signin');
    if (request === accessRequest) publishAccess(result.value);
  } catch {
    if (request === accessRequest) {
      accessMessage(messages.signinFailed);
      passwordInput.focus();
    }
  } finally {
    submitting = false;
    signinButton.disabled = false;
  }
});

logout.addEventListener('click', async () => {
  if (submitting || member.hidden) return;
  const request = ++accessRequest;
  submitting = true;
  logout.disabled = true;
  accessMessage('');
  try {
    const result = await applicationRequest('/api/access/sessions/current', 'DELETE');
    if (request !== accessRequest) return;
    if (!result.ok && result.status !== 401) throw new Error('logout');
    signin.reset();
    publishAccess({mode: 'accounts', user: null});
    document.getElementById('account-id').focus();
  } catch {
    if (request === accessRequest) accessMessage(messages.logoutFailed);
  } finally {
    submitting = false;
    logout.disabled = false;
  }
});

void refreshAccess();
window.addEventListener('focus', () => void refreshAccess());
document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'visible') void refreshAccess();
});
