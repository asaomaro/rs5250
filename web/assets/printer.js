import {applicationRequest} from './app.js';

const element = id => document.getElementById(`printer-${id}`);
const panel = element('view');
const jobs = element('jobs');
const details = element('details');
const viewport = element('preview');
const download = element('download');
const print = element('print');
const reload = element('reload');
const written = element('written');
const cancel = element('cancel');
const outcome = element('outcome');
const evictions = element('evictions');
const confirmation = element('confirmation');
const confirmationText = element('confirmation-text');
const dismiss = element('dismiss');
const accept = element('accept');

const states = {
  connecting: 'プリンターに接続しています',
  ready: 'プリンターに接続しました',
  waiting_for_output: '帳票の出力判断を待っています',
  resolving_output: '出力判断の応答を送っています',
  closing: 'プリンターの接続を終了しています',
  closed: 'プリンターを切断しました',
  failed: 'プリンターとの通信を継続できませんでした',
};
const failures = {
  confirmation_timeout: '出力判断の期限が切れました',
  hold_limit: '保留中に受信したデータが上限に達しました',
  report_queue_full: '受信した帳票を処理できず接続を終了しました',
};
const deliveries = {
  flushed: 'ホストに応答を送信しました',
  not_sent: 'ホストに応答を送信していません',
  unknown: 'ホストへの送達を確認できませんでした',
};
const judgments = {
  awaiting: '出力判断待ち',
  flushed: '受信応答送信済み',
  written: '出力済みとして応答',
  cancelled: '帳票破棄を選択',
};
const labels = {
  written: '出力済みとして応答',
  cancel: '帳票を破棄して応答',
  scs: 'SCS帳票',
  host_transformed: 'ホスト変換済み',
};
const messages = {
  missing: 'この帳票は取得できません',
  previewError: 'プレビューを読み込めませんでした',
  printError: '印刷画面を開けませんでした',
  refused: '出力判断を受け付けられませんでした',
  busy: 'プリンターは現在使用中です',
  uncertain: '出力判断の結果を確認できませんでした',
};

let context = null;
let reports = [];
let fingerprint = '';
let frame = null;
let previewTimer = null;
let shown = null;
let rendered = false;
let prompt = null;
let submitting = false;
let localOutcome = null;
const blockedJudgments = new Map();

function describe(receipt) {
  if (!receipt || !deliveries[receipt.delivery]) return '';
  const choice = labels[receipt.decision];
  return [`帳票 ${receipt.job}`, choice, deliveries[receipt.delivery]].filter(Boolean).join('　');
}

export function printerStatus(snapshot) {
  const primary = failures[snapshot.failure] ?? states[snapshot.state] ?? states.failed;
  if (!['closed', 'failed'].includes(snapshot.state)) return primary;
  return [primary, describe(snapshot.last_decision), describe(snapshot.abandoned_decision)]
    .filter(Boolean).join('　');
}

function reportPath(active, id, suffix) {
  return `/api/printers/${encodeURIComponent(active)}/jobs/${id}/${suffix}`;
}

function selected() {
  return reports.find(job => String(job.id) === jobs.value);
}

function clearFrame() {
  clearTimeout(previewTimer);
  previewTimer = null;
  frame?.remove();
  frame = null;
  shown = null;
  rendered = false;
  print.disabled = true;
  reload.hidden = true;
}

function preview(job) {
  if (shown === job.id) return;
  clearFrame();
  shown = job.id;
  const url = reportPath(context.handle, job.id, 'preview');
  const page = document.createElement('iframe');
  page.title = `帳票 ${job.id} のプレビュー`;
  page.setAttribute('sandbox', 'allow-same-origin allow-modals');
  function previewFailed() {
    if (frame !== page || rendered) return;
    reload.hidden = false;
    details.textContent = messages.previewError;
  }
  page.addEventListener('load', () => {
    if (frame !== page) return;
    clearTimeout(previewTimer);
    previewTimer = null;
    const doc = page.contentDocument;
    rendered = doc?.URL === new URL(url, location.origin).href
      && doc.contentType === 'text/html' && Boolean(doc.querySelector('.page .pg'));
    print.disabled = !rendered;
    reload.hidden = rendered;
    if (!rendered) previewFailed();
  });
  page.src = url;
  frame = page;
  previewTimer = setTimeout(previewFailed, 8000);
  viewport.replaceChildren(page);
}

function closePrompt(restore) {
  const previous = prompt;
  prompt = null;
  if (confirmation.open) confirmation.close();
  if (restore && context) {
    const target = previous?.trigger;
    if (target && !target.disabled) target.focus({preventScroll: true});
    else jobs.focus({preventScroll: true});
  }
}

function updateControls() {
  const job = selected();
  const canJudge = job?.judgment === 'awaiting' && !submitting && !blockedJudgments.has(job.id);
  written.disabled = !canJudge;
  cancel.disabled = !canJudge;
  if (prompt && (job?.id !== prompt.id || !canJudge)) closePrompt(true);
  if (!job) {
    clearFrame();
    download.hidden = true;
    download.removeAttribute('href');
    print.hidden = true;
    details.textContent = '';
    return;
  }
  const judgment = blockedJudgments.get(job.id) === 'uncertain' && localOutcome?.job !== job.id
    ? messages.uncertain : judgments[job.judgment];
  details.textContent = [labels[job.format], Number.isInteger(job.pages) ? `${job.pages}ページ` : '',
    job.boundary === 'clear' && 'CLEARで終了', job.truncated && '末尾に未完了のデータがあります',
    judgment, !job.available && messages.missing].filter(Boolean).join('　');
  const available = job.available === true;
  download.hidden = !available;
  if (available) download.href = reportPath(context.handle, job.id, 'file');
  else download.removeAttribute('href');
  const availablePreview = available && job.format === 'scs';
  print.hidden = !availablePreview;
  if (availablePreview) preview(job);
  else clearFrame();
  print.disabled = !rendered;
}

function showJobs(next) {
  const signature = JSON.stringify(next);
  if (fingerprint === signature) return;
  fingerprint = signature;
  const previous = jobs.value;
  reports = next;
  const placeholder = new Option(next.length ? '帳票を選択してください' : '受信した帳票はありません', '');
  const options = next.map(job => new Option(`帳票 ${job.id}`, String(job.id)));
  jobs.replaceChildren(placeholder, ...options);
  jobs.value = options.some(option => option.value === previous) ? previous : '';
  jobs.disabled = !options.length;
  updateControls();
}

/** The connection controller owns credential/handle changes. The pane owns only one job preview. */
export function renderPrinter(handle, snapshot, onRevoked) {
  const entering = panel.hidden;
  if (!context) context = {handle, onRevoked};
  panel.hidden = false;
  showJobs(snapshot.jobs ?? []);
  for (const id of blockedJudgments.keys()) {
    if (!reports.some(job => job.id === id && job.judgment === 'awaiting')) blockedJudgments.delete(id);
  }
  const removed = snapshot.evicted_jobs ?? 0;
  const evictionText = removed ? `保持上限により ${removed} 件の帳票が取り除かれました` : '';
  if (evictions.textContent !== evictionText) evictions.textContent = evictionText;
  if (localOutcome?.job === snapshot.last_decision?.job) localOutcome = null;
  const notice = localOutcome?.text ?? describe(snapshot.last_decision);
  if (outcome.textContent !== notice) outcome.textContent = notice;
  if (entering) (jobs.disabled ? panel : jobs).focus({preventScroll: true});
}

export function resetPrinter() {
  context = null;
  submitting = false;
  localOutcome = null;
  blockedJudgments.clear();
  closePrompt(false);
  clearFrame();
  reports = [];
  fingerprint = '';
  jobs.replaceChildren();
  jobs.disabled = true;
  details.textContent = '';
  download.hidden = true;
  download.removeAttribute('href');
  print.hidden = true;
  outcome.textContent = '';
  evictions.textContent = '';
  panel.hidden = true;
}

function ask(choice, trigger) {
  const job = selected();
  if (!context || !job || job.judgment !== 'awaiting' || blockedJudgments.has(job.id) || submitting || confirmation.open) return;
  prompt = {id: job.id, choice, trigger};
  confirmationText.textContent = choice === 'written'
    ? `帳票 ${job.id} を出力済みとしてホストに応答しますか`
    : `帳票 ${job.id} を破棄してホストに応答しますか`;
  accept.textContent = labels[choice];
  confirmation.showModal();
  dismiss.focus();
}

async function decide() {
  if (!prompt || !context) return;
  const active = context;
  const {id, choice} = prompt;
  closePrompt(true);
  submitting = true;
  updateControls();
  try {
    const reply = await applicationRequest(reportPath(active.handle, id, 'decision'), 'POST',
      {decision: choice});
    if (active !== context) return;
    if (reply.status === 401 || reply.status === 403) {
      active.onRevoked();
      return;
    }
    let text;
    if (reply.ok && reply.value.accepted) {
      blockedJudgments.set(id, 'recorded');
      text = describe(reply.value);
    } else if (reply.value?.code === 'PRINTER_BUSY') text = messages.busy;
    else if (reply.status >= 500) {
      blockedJudgments.set(id, 'uncertain');
      text = messages.uncertain;
    } else text = messages.refused;
    localOutcome = {job: id, text};
  } catch {
    if (active === context) {
      // A lost HTTP receipt can leave the owned decision in flight after the browser times out.
      blockedJudgments.set(id, 'uncertain');
      localOutcome = {job: id, text: messages.uncertain};
    }
  } finally {
    if (active === context) {
      outcome.textContent = localOutcome?.text ?? '';
      submitting = false;
      updateControls();
      jobs.focus({preventScroll: true});
    }
  }
}

jobs.addEventListener('change', () => {
  if (localOutcome?.job !== selected()?.id) localOutcome = null;
  updateControls();
});
reload.addEventListener('click', () => {
  const job = selected();
  if (!context || !job?.available || job.format !== 'scs') return;
  clearFrame();
  preview(job);
  jobs.focus({preventScroll: true});
});
written.addEventListener('click', () => ask('written', written));
cancel.addEventListener('click', () => ask('cancel', cancel));
dismiss.addEventListener('click', () => closePrompt(true));
accept.addEventListener('click', () => void decide());
confirmation.addEventListener('cancel', event => {
  event.preventDefault();
  closePrompt(true);
});
print.addEventListener('click', () => {
  if (!frame || !rendered || !context) return;
  const active = context;
  try {
    frame.contentWindow.print();
  } catch {
    details.textContent = messages.printError;
  } finally {
    if (context === active && !print.hidden) print.focus({preventScroll: true});
  }
});
