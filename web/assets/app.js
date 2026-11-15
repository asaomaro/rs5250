// 20261115-native-fresh-install D5: new foundation only; no old settings or storage are imported.
const messages = Object.freeze({
  heading: 'Rust版の基盤を起動しました',
  healthy: 'サーバーが稼働しています',
  unavailable: 'サーバーの状態を確認できませんでした'
});
const root = document.getElementById('foundation');
const status = document.getElementById('foundation-status');
const theme = document.getElementById('theme');

/** Theme is an explicit choice for this page; startup never reads old browser storage. */
theme.addEventListener('change', () => {
  if (['system', 'light', 'dark'].includes(theme.value)) {
    document.documentElement.dataset.theme = theme.value;
  }
});

/** Only the owned same-origin health endpoint decides readiness; no connection feature is simulated. */
async function initialize() {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 3000);
  try {
    const response = await fetch('/healthz', {signal: controller.signal, cache: 'no-store'});
    const health = await response.json();
    if (!response.ok || !health || typeof health !== 'object' || Array.isArray(health) ||
        Object.keys(health).length !== 1 || health.status !== 'ok') throw new Error('health');
    document.getElementById('foundation-heading').textContent = messages.heading;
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
