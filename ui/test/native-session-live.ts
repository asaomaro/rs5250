import {NativeApi} from '../src/native/api.js';
import {nativeDraft} from '../src/native/draft.js';

const input = JSON.parse(await Bun.stdin.text()) as {
  origin: string;
  password: string;
  port: number;
  port3270: number;
  portVt: number;
  portPrinter: number;
  portPrinterHpt: number;
};
const validPort = (value: unknown) => Number.isInteger(value) && (value as number) >= 1 && (value as number) <= 65535;
if (
  !/^http:\/\/127\.0\.0\.1:[0-9]+\/$/.test(input.origin) ||
  typeof input.password !== 'string' ||
  !validPort(input.port) ||
  !validPort(input.port3270) ||
  !validPort(input.portVt) ||
  !validPort(input.portPrinter) ||
  !validPort(input.portPrinterHpt)
) throw new Error('invalid isolated fixture');
const original = globalThis.fetch;
let cookie = '';
globalThis.fetch = (async (path, options) => {
  const headers = new Headers(options?.headers);
  headers.set('Origin', input.origin.slice(0, -1));
  if (cookie) headers.set('Cookie', cookie);
  const response = await original(new URL(String(path), input.origin), {...options, headers, redirect: 'error'});
  const updated = response.headers.get('set-cookie');
  if (updated) cookie = /Max-Age=0(?:;|$)/i.test(updated) ? '' : updated.split(';', 1)[0]!;
  return response;
}) as typeof fetch;
function check(value: unknown, label?: string) {
  if (!value) throw new Error(`native Vue store contract mismatch${label ? `: ${label}` : ''}`);
}
async function eventually(predicate: () => boolean, label?: string) {
  const deadline = Date.now() + 8000;
  while (!predicate()) {
    if (Date.now() > deadline) throw new Error(`native Vue store timeout${label ? `: ${label}` : ''}`);
    await Bun.sleep(25);
  }
}

const api = new NativeApi();
await api.signIn('fixture-admin', input.password);
const {authStore} = await import('../src/stores/auth.js');
const {systemsStore} = await import('../src/stores/systems.js');
const {sessionsStore} = await import('../src/stores/sessions.js');
const {vtStore} = await import('../src/stores/vt.js');
const {workspaceStore} = await import('../src/stores/workspace.js');
const {openNativeSession, openNativePrinter, retireNativeSession} = await import('../src/native/vue-session.js');
const {sendKey, sendNativeVtInput, sendNativeVtResize, decideNativePrinter} = await import('../src/session-controller.js');
await authStore.refresh();
await systemsStore.refresh();

// 1. Settings CRUD across 5250, TN3270, VT, and 5250 Printer
const system = await systemsStore.createSystem({name: 'Fixture system', host: '127.0.0.1', port: input.port, tls: false});
const configured = await systemsStore.createSession({name: 'Fixture display', system: system.ref, sessionType: 'display', ccsid: 37});
await systemsStore.updateSystem(system.ref, {name: 'Fixture renamed', host: '127.0.0.1', port: input.port, tls: false});
await systemsStore.updateSession(configured.ref, {name: 'Display renamed', system: system.ref, sessionType: 'display', ccsid: 37});
const disposable = await systemsStore.createSystem({name: 'Temporary fixture', host: '127.0.0.1', tls: false});
const disposableSession = await systemsStore.createSession({name: 'Temporary display', system: disposable.ref, sessionType: 'display', ccsid: 37});
await systemsStore.removeSession(disposableSession.ref); await systemsStore.removeSystem(disposable.ref);
check(!systemsStore.systems.some(row => row.ref === disposable.ref), 'disposable removed');

const sys3270 = await systemsStore.createSystem({name: 'Fixture 3270', host: '127.0.0.1', port: input.port3270, tls: false});
const ses3270 = await systemsStore.createSession({name: 'Mainframe 3270', system: sys3270.ref, sessionType: 'display', terminal: '3270'});
const sysVt = await systemsStore.createSystem({name: 'Fixture VT', host: '127.0.0.1', port: input.portVt, tls: false});
const sesVt = await systemsStore.createSession({name: 'Shell VT', system: sysVt.ref, sessionType: 'display', terminal: 'vt', vtEncoding: 'utf-8'});
const sysPrt = await systemsStore.createSystem({name: 'Fixture Printer', host: '127.0.0.1', port: input.portPrinter, tls: false});
const sesPrt = await systemsStore.createSession({name: 'SCS Printer', system: sysPrt.ref, sessionType: 'printer', ccsid: 939});
const sysHpt = await systemsStore.createSystem({name: 'Fixture HPT Printer', host: '127.0.0.1', port: input.portPrinterHpt, tls: false});
const sesHpt = await systemsStore.createSession({name: 'HPT Printer', system: sysHpt.ref, sessionType: 'printer', ccsid: 939});
const personalSettings = await api.settings('personal');
const prtId = sesPrt.ref.slice('personal:'.length);
const hptId = sesHpt.ref.slice('personal:'.length);
await api.replaceSettings('personal', {
  version: personalSettings.version,
  configuration: {
    systems: personalSettings.configuration.systems,
    sessions: personalSettings.configuration.sessions.map(row =>
      row.id === prtId ? {...row, printer_options: {output_mode: 'confirm'}}
      : row.id === hptId ? {...row, printer_options: {output_mode: 'confirm', transform_to: '*HP4'}}
      : row,
    ),
  },
});
await systemsStore.refresh();

// 2. 5250 Display regression
const handle = await openNativeSession(configured.ref, 'Fixture display', {terminal: '5250'}, system.ref);
const state = sessionsStore.get(handle)!;
check(state && state.client.kind === 'native', '5250 client kind');
if (state.client.kind !== 'native') throw new Error('wrong native client');
await eventually(() => state.nativeView?.fields.length === 2 && !state.nativeView.locked, '5250 ready');
check(state.ccsid === 37 && state.snapshot?.fields[1]?.hidden === true, '5250 hidden field');
state.edits.set(1, 'AB'); state.edits.set(2, 'XY');
const action = nativeDraft(state, 'Enter', {row: 1, col: 3});
const outcome = await state.client.input(state.nativeView!.version, action);
check(outcome === 'accepted', '5250 input accepted');
check(state.edits.size === 0, '5250 edits cleared');
retireNativeSession(handle);
check(sessionsStore.get(handle) === undefined && state.snapshot === undefined && state.nativeView === undefined, '5250 retired');

// 3. TN3270 Display live roundtrip
const handle3270 = await openNativeSession(ses3270.ref, 'Mainframe 3270', {terminal: '3270'}, sys3270.ref);
const state3270 = sessionsStore.get(handle3270)!;
check(state3270 && state3270.client.kind === 'native', '3270 client kind');
await eventually(() => state3270.snapshot?.rows === 24 && state3270.snapshot?.cols === 80 && state3270.snapshot.fields.length === 4, '3270 projected');
const editable3270 = state3270.snapshot!.fields.filter(f => !f.protected);
check(editable3270.length === 2, '3270 editable fields');
check(editable3270[0]?.hidden === false && editable3270[1]?.hidden === true, '3270 hidden flag');
check(state3270.snapshot!.cells[0]!.slice(17, 23).every(cell => cell.char === ' '), '3270 hidden cells masked');
state3270.edits.set(editable3270[0]!.index, 'B');
state3270.edits.set(editable3270[1]!.index, 'D');
sendKey(handle3270, 'Enter');
await eventually(() => state3270.nativeFrame?.locked === true, '3270 locked after Enter');
check(state3270.edits.size === 0, '3270 edits cleared');
retireNativeSession(handle3270);
check(sessionsStore.get(handle3270) === undefined && state3270.snapshot === undefined && state3270.nativeFrame === undefined, '3270 retired');

// 4. VT Display live roundtrip
const handleVt = await openNativeSession(sesVt.ref, 'Shell VT', {terminal: 'vt'}, sysVt.ref);
const stateVt = sessionsStore.get(handleVt)!;
check(stateVt && stateVt.client.kind === 'native', 'VT client kind');
await eventually(() => {
  const view = vtStore.get(handleVt);
  return view?.rows === 24 && view?.cols === 80 && view.lines[0]?.[0]?.text === 'X';
}, 'VT projected');
const vtLine0 = vtStore.get(handleVt)!.lines[0]!;
check(vtLine0.some(run => run.text.includes('界')), 'VT wide char');
check(!vtLine0.some(run => run.text.includes('Z')), 'VT hidden char masked');
sendNativeVtInput(handleVt, {text: 'hi'});
await eventually(() => vtStore.get(handleVt)?.lines[1]?.some(run => run.text.includes('BOK')) === true, 'VT input echoed');
sendNativeVtResize(handleVt, 30, 90);
await eventually(() => {
  const view = vtStore.get(handleVt);
  return view?.rows === 30 && view?.cols === 90;
}, 'VT resized');
retireNativeSession(handleVt);
check(sessionsStore.get(handleVt) === undefined && vtStore.get(handleVt) === undefined && stateVt.nativeFrame === undefined, 'VT retired');

// 5. 5250 Printer live roundtrip (SCS preview + file + explicit EOJ decision)
const handlePrt = await openNativePrinter(sesPrt.ref, 'SCS Printer', {terminal: '5250'}, sysPrt.ref);
const statePrt = sessionsStore.get(handlePrt)!;
check(statePrt && statePrt.kind === 'printer' && statePrt.client.kind === 'native-printer', 'printer kind');
await eventually(() => statePrt.nativePrinter?.state === 'waiting_for_output' && statePrt.nativePrinter.jobs.length === 1 && statePrt.nativePrinter.jobs[0]?.judgment === 'awaiting', 'printer awaiting');
const job = statePrt.nativePrinter!.jobs[0]!;
check(job.format === 'scs' && job.pages === 2 && job.available === true, 'printer job flags');
const previewRes = await fetch(`/api/printers/${encodeURIComponent(handlePrt)}/jobs/${job.id}/preview`);
check(previewRes.status === 200, 'printer preview 200');
const previewHtml = await previewRes.text();
check(previewHtml.includes('一') && previewHtml.includes('&lt;'), 'printer preview content');
const fileRes = await fetch(`/api/printers/${encodeURIComponent(handlePrt)}/jobs/${job.id}/file`);
check(fileRes.status === 200 && (await fileRes.text()) === previewHtml, 'printer file matches preview');
await decideNativePrinter(handlePrt, job.id, 'written');
await eventually(() => statePrt.nativePrinter?.jobs[0]?.judgment === 'written', 'printer judgment written');

// 5b. 5250 HPT Printer live roundtrip (non-preview + opaque /file + explicit cancel EOJ)
const handleHpt = await openNativePrinter(sesHpt.ref, 'HPT Printer', {terminal: '5250'}, sysHpt.ref);
const stateHpt = sessionsStore.get(handleHpt)!;
check(stateHpt && stateHpt.kind === 'printer' && stateHpt.client.kind === 'native-printer', 'HPT printer kind');
await eventually(() => stateHpt.nativePrinter?.state === 'waiting_for_output' && stateHpt.nativePrinter.jobs.length === 1 && stateHpt.nativePrinter.jobs[0]?.judgment === 'awaiting', 'HPT awaiting');
const hptJob = stateHpt.nativePrinter!.jobs[0]!;
check(hptJob.format === 'host_transformed' && hptJob.pages === null && hptJob.available === true, 'HPT job flags');
const hptPreviewRes = await fetch(`/api/printers/${encodeURIComponent(handleHpt)}/jobs/${hptJob.id}/preview`);
check(hptPreviewRes.status === 404, 'HPT preview 404');
const hptFileRes = await fetch(`/api/printers/${encodeURIComponent(handleHpt)}/jobs/${hptJob.id}/file`);
check(hptFileRes.status === 200, 'HPT file 200');
const hptBytes = new Uint8Array(await hptFileRes.arrayBuffer());
const expectedHpt = new Uint8Array([0x1b, 0x25, 0xff, 0x00, 0xfe, 0x3c, 0x42, 0x3e]);
check(hptBytes.length === expectedHpt.length && hptBytes.every((b, i) => b === expectedHpt[i]), 'HPT opaque bytes exact');
await decideNativePrinter(handleHpt, hptJob.id, 'cancel');
await eventually(() => stateHpt.nativePrinter?.jobs[0]?.judgment === 'cancelled' && stateHpt.nativePrinter.jobs[0]?.available === false, 'HPT judgment cancelled');
const hptAfterCancel = await fetch(`/api/printers/${encodeURIComponent(handleHpt)}/jobs/${hptJob.id}/file`);
check(hptAfterCancel.status === 404, 'HPT file 404 after cancel');

// 6. Logout closes active 5250 display, SCS printer, and HPT printer handles and clears scopes
const second = await openNativeSession(configured.ref, 'Fixture display', {terminal: '5250'}, system.ref);
const secondState = sessionsStore.get(second)!;
await eventually(() => secondState.nativeView?.fields.length === 2 && !secondState.nativeView.locked, 'second 5250 ready');
await authStore.logout();
check(sessionsStore.get(second) === undefined && secondState.snapshot === undefined && secondState.nativeView === undefined, 'logout cleared 5250');
check(sessionsStore.get(handlePrt) === undefined && statePrt.nativePrinter === undefined, 'logout cleared printer');
check(sessionsStore.get(handleHpt) === undefined && stateHpt.nativePrinter === undefined, 'logout cleared HPT printer');
check(systemsStore.systems.length === 0 && systemsStore.sessions.length === 0 && systemsStore.menuSystem === undefined, 'logout cleared scopes');
check(!workspaceStore.groups().some(group => group.tabs.includes(second) || group.tabs.includes(handlePrt) || group.tabs.includes(handleHpt)), 'logout cleared tabs');
check((await api.access()).user === null, 'logout cleared access');
await Bun.write(Bun.stdout, JSON.stringify({
  vue_stores_native_http: true,
  native_settings_crud: true,
  saved_selection: true,
  typed_draft_single_aid: true,
  tn3270_projection_edit_aid: true,
  vt_projection_input_resize: true,
  printer_scs_preview_file_eoj: true,
  printer_hpt_file_cancel_eoj: true,
  disconnect: true,
  logout_clears_content_and_scopes: true,
  synthetic_only: true,
  node_absent: true,
}) + '\n');
