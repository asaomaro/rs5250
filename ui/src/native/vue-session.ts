/** Keep the original Vue workspace/store lifetime; replace only the native connection boundary. */
import {NativeTerminalClient} from './terminal-client.js';
import {NativePrinterClient} from './printer-client.js';
import {watch} from 'vue';
import {NativeApi, NativeRequestError} from './api.js';
import {parseSettingsRef} from './settings.js';
import {screenForVue, publicText} from './screen.js';
import {screenFor3270, vtFrameForVue} from './frame.js';
import {beep} from '../beep.js';
import {sessionsStore, type SessionMeta, type SessionState} from '../stores/sessions.js';
import {vtStore} from '../stores/vt.js';
import {authStore} from '../stores/auth.js';
import {viewSettings} from '../stores/viewSettings.js';
import {workspaceStore} from '../stores/workspace.js';
import {MSG_CONNECTION_LOST, MSG_SESSION_ENDED, MSG_NATIVE_DISPLAY_CHANGED, MSG_ASSOC_PRINTER_ISSUE} from '../composables/opMessages.js';

const opening = new Set<NativeTerminalClient>();
const openingPrinters = new Set<NativePrinterClient>();
const associationPollers = new Map<string, AbortController>();
const attachingAssociated = new Set<string>();

function stopAssociationPoll(displayId: string): void {
  const controller = associationPollers.get(displayId);
  if (controller) {
    controller.abort();
    associationPollers.delete(displayId);
  }
}

/** Poll GET /api/terminals/{handle}/printer until resolved (none/device/ready/unavailable) or closed. */
function startAssociationPoll(displayId: string, api = new NativeApi()): void {
  stopAssociationPoll(displayId);
  const controller = new AbortController();
  associationPollers.set(displayId, controller);
  void (async () => {
    try {
      while (!controller.signal.aborted) {
        const state = sessionsStore.get(displayId);
        if (!state || state.client.kind !== 'native' || state.link?.state !== 'connected') break;
        const result = await api.associatedPrinter(displayId, controller.signal);
        if (controller.signal.aborted) break;
        const current = sessionsStore.get(displayId);
        if (!current || current.client !== state.client) break;
        if (result.state === 'none' || result.state === 'device') {
          delete current.nativeAssociatedPrinter;
          break;
        }
        if (result.state === 'unavailable') {
          current.nativeAssociatedPrinter = {state: 'unavailable', ...(result.reason ? {reason: result.reason} : {})};
          if (result.reason) {
            current.notice = MSG_ASSOC_PRINTER_ISSUE[result.reason];
          }
          break;
        }
        if (result.state === 'ready') {
          current.nativeAssociatedPrinter = {state: 'ready', handle: result.handle, label: result.label};
          break;
        }
        await new Promise<void>(resolve => {
          const timer = setTimeout(done, 250);
          function done() { clearTimeout(timer); controller.signal.removeEventListener('abort', done); resolve(); }
          if (controller.signal.aborted) done(); else controller.signal.addEventListener('abort', done, {once: true});
        });
      }
    } catch {
      // Transient or aborted poll does not break the live 5250 display session.
    } finally {
      if (associationPollers.get(displayId) === controller) associationPollers.delete(displayId);
    }
  })();
}

function clearContent(state: Pick<SessionState, 'snapshot' | 'edits' | 'nativeCompletions' | 'nativeView' | 'nativeFrame' | 'nativePrinter' | 'nativeAssociatedPrinter' | 'reports' | 'selectedReportId' | 'wire' | 'eitherDbcsOn' | 'awaitingFieldExit' | 'busy' | 'loading'>): void {
  state.snapshot = undefined; state.edits.clear();
  delete state.nativeCompletions; delete state.nativeView; delete state.nativeFrame; delete state.nativePrinter;
  delete state.nativeAssociatedPrinter;
  if (state.reports) state.reports = [];
  delete state.selectedReportId;
  delete state.wire; delete state.eitherDbcsOn; delete state.awaitingFieldExit;
  state.busy = false; state.loading = false;
}

/** This path accepts saved native identities only, with no legacy settings/URL fallback. */
export async function openNativeSession(reference: string, label: string, meta?: SessionMeta, systemRef?: string): Promise<string> {
  const selected = parseSettingsRef(reference);
  if (!selected) throw new NativeRequestError(0, 'INVALID_SESSION');
  const client = new NativeTerminalClient({
    view(view, origin) {
      const handle = client.connection;
      const state = handle ? sessionsStore.get(handle) : undefined;
      if (!state || state.client !== client) return;
      const prevAlarm = state.nativeView?.alarm_count ?? 0;
      if (view.alarm_count > prevAlarm) beep();
      if (view.katakana_variant !== undefined) state.katakanaVariant = view.katakana_variant;
      if (view.reserved_by !== undefined) {
        sessionsStore.setReserved(state.sessionId, view.reserved_by ?? undefined);
      }
      if (state.nativeView?.version === view.version) {
        const prevError = state.nativeView.error_message;
        state.nativeView = view;
        if (state.snapshot) {
          if (view.message_waiting) state.snapshot.messageWaiting = true;
          else delete state.snapshot.messageWaiting;
          if (view.error_message) {
            state.snapshot.systemMessage = view.error_area
              ? publicText(view, view.error_area.row * view.cols + view.error_area.start_col, view.error_area.width)
              : publicText(view, (view.rows - 1) * view.cols, view.cols);
            if (view.error_area) {
              state.snapshot.systemMessageArea = {
                row: view.error_area.row + 1,
                col: view.error_area.start_col + 1,
                width: view.error_area.width,
              };
            } else {
              delete state.snapshot.systemMessageArea;
            }
            if (!prevError || state.snapshot.systemMessageSeq === undefined) {
              state.snapshot.systemMessageSeq = (state.snapshot.systemMessageSeq ?? Number(view.version)) + 1;
            }
          } else {
            delete state.snapshot.systemMessage;
            delete state.snapshot.systemMessageSeq;
            delete state.snapshot.systemMessageArea;
          }
        }
        return;
      }
      const hadDraft = state.edits.size !== 0;
      state.nativeView = view;
      state.ccsid = view.ccsid;
      sessionsStore.updateScreen(state.sessionId, screenForVue(state.sessionId, view));
      if (hadDraft && origin === 'host') state.notice = MSG_NATIVE_DISPLAY_CHANGED;
    },
    frame(protocol, frame, origin) {
      const handle = client.connection;
      const state = handle ? sessionsStore.get(handle) : undefined;
      if (!state || state.client !== client) return;
      const prevAlarm = state.nativeFrame?.alarm_count ?? 0;
      if ((frame.alarm_count ?? 0) > prevAlarm) beep();
      if (frame.reserved_by !== undefined) {
        sessionsStore.setReserved(state.sessionId, frame.reserved_by ?? undefined);
      }
      if (protocol === 'tn3270') {
        if (frame.is_ibm_i !== undefined) state.ibmI3270 = frame.is_ibm_i;
        if (typeof frame.assigned_device === 'string' && frame.assigned_device.length > 0) {
          state.job = {...state.job, name: frame.assigned_device};
        }
      }
      if (state.nativeFrame?.version === frame.version && state.nativeFrame?.input_version === frame.input_version) {
        state.nativeFrame = frame;
        if (protocol === 'vt') {
          if (frame.host_echoes !== undefined) vtStore.setHostEchoes(state.sessionId, frame.host_echoes);
          if (frame.title !== undefined) vtStore.setTitle(state.sessionId, frame.title);
        }
        return;
      }
      const hadDraft = state.edits.size !== 0;
      state.nativeFrame = frame;
      if (protocol === 'vt') {
        vtStore.apply(state.sessionId, vtFrameForVue(frame));
      } else {
        sessionsStore.updateScreen(state.sessionId, screenFor3270(state.sessionId, frame));
        if (hadDraft && origin === 'host') state.notice = MSG_NATIVE_DISPLAY_CHANGED;
      }
    },
    ended(reason) {
      // close() may already have retired the handle, so use the tab's client identity as owner.
      const state = sessionsStore.all.find(state => state.client === client);
      if (!state) return;
      stopAssociationPoll(state.sessionId);
      sessionsStore.markLost(state.sessionId, reason === 'closed' ? 'hostEnded' : 'transport');
      clearContent(state);
      vtStore.setConnected(state.sessionId, false, reason === 'closed' ? MSG_SESSION_ENDED : MSG_CONNECTION_LOST);
      state.notice = reason === 'closed' ? MSG_SESSION_ENDED : MSG_CONNECTION_LOST;
    },
  });
  opening.add(client);
  try {
    const payload = await client.connectDisplay(selected.id, selected.scope);
    const handle = client.connection;
    if (!handle) throw new NativeRequestError(0, 'CLOSED');
    if (payload.protocol === 'tn5250') {
      const snapshot = screenForVue(handle, payload.view);
      const katakanaVariant = payload.view.katakana_variant ?? meta?.katakanaVariant;
      sessionsStore.add({sessionId: handle, label, snapshot, nativeView: payload.view,
        edits: new Map(), cursor: snapshot.cursor, link: {state: 'connected'},
        resumability: 'not-resumable', readOnly: false, ccsid: payload.view.ccsid, client,
        ...(katakanaVariant !== undefined ? {katakanaVariant} : {}),
        ...(typeof payload.view.reserved_by === 'string' ? {reservedBy: payload.view.reserved_by} : {}),
        configRef: reference, ...(systemRef === undefined ? {} : {systemRef}),
        ...(meta === undefined ? {} : {meta}),
      });
      startAssociationPoll(handle);
    } else if (payload.protocol === 'tn3270') {
      const snapshot = screenFor3270(handle, payload.frame);
      sessionsStore.add({sessionId: handle, label, snapshot, nativeFrame: payload.frame,
        edits: new Map(), cursor: snapshot.cursor, link: {state: 'connected'},
        resumability: 'not-resumable', readOnly: false, client,
        ...(payload.frame.is_ibm_i !== undefined ? {ibmI3270: payload.frame.is_ibm_i} : {}),
        ...(typeof payload.frame.reserved_by === 'string' ? {reservedBy: payload.frame.reserved_by} : {}),
        ...(typeof payload.frame.assigned_device === 'string' && payload.frame.assigned_device.length > 0 ? {job: {name: payload.frame.assigned_device}} : {}),
        configRef: reference, ...(systemRef === undefined ? {} : {systemRef}),
        meta: {...meta, host: meta?.host ?? '', terminal: '3270'},
      });
    } else {
      vtStore.create(handle, vtFrameForVue(payload.frame), {
        encoding: meta?.vtEncoding ?? 'utf-8',
        ibmI: payload.frame.is_ibm_i ?? false,
        hostEchoes: payload.frame.host_echoes ?? true,
      });
      sessionsStore.add({sessionId: handle, label, snapshot: undefined, nativeFrame: payload.frame,
        edits: new Map(), cursor: {row: 1, col: 1}, link: {state: 'connected'},
        resumability: 'not-resumable', readOnly: false, client,
        ...(typeof payload.frame.reserved_by === 'string' ? {reservedBy: payload.frame.reserved_by} : {}),
        configRef: reference, ...(systemRef === undefined ? {} : {systemRef}),
        meta: {...meta, host: meta?.host ?? '', terminal: 'vt'},
      });
    }
    workspaceStore.addSession(handle, systemRef);
    return handle;
  } catch (error) {
    await client.close().catch(() => {});
    throw error;
  } finally { opening.delete(client); }
}

/** Open a saved 5250 printer via /api/printers under one tab-owned handle. */
export async function openNativePrinter(reference: string, label: string, meta?: SessionMeta, systemRef?: string): Promise<string> {
  const selected = parseSettingsRef(reference);
  if (!selected) throw new NativeRequestError(0, 'INVALID_SESSION');
  const seenJobIds = new Set<number>();
  const client = new NativePrinterClient({
    summary(summary) {
      const handle = client.connection;
      const state = handle ? sessionsStore.get(handle) : undefined;
      if (!state || state.client !== client) return;
      let unseen = 0;
      for (const job of summary.jobs) {
        if (!seenJobIds.has(job.id)) {
          seenJobIds.add(job.id);
          unseen++;
        }
      }
      if (unseen > 0) {
        state.unread = (state.unread ?? 0) + unseen;
      }
      state.nativePrinter = {
        handle: summary.handle,
        state: summary.state,
        failure: summary.failure,
        jobs: summary.jobs,
        evictedJobs: summary.evicted_jobs,
        lastDecision: summary.last_decision,
        abandonedDecision: summary.abandoned_decision,
      };
      const live = summary.state === 'ready' || summary.state === 'waiting_for_output' || summary.state === 'resolving_output';
      state.state = live ? 'listening' : summary.state === 'failed' ? 'error' : 'stopped';
      state.stateSeq = (state.stateSeq ?? 0) + 1;
      if (!state.selectedReportId && summary.jobs.length > 0) {
        state.selectedReportId = String(summary.jobs[summary.jobs.length - 1]!.id);
      }
    },
    ended(reason) {
      const state = sessionsStore.all.find(s => s.client === client);
      if (!state) return;
      sessionsStore.markLost(state.sessionId, reason === 'closed' ? 'hostEnded' : 'transport');
      state.state = reason === 'closed' ? 'stopped' : 'error';
      state.stateSeq = (state.stateSeq ?? 0) + 1;
      clearContent(state);
      state.notice = reason === 'closed' ? MSG_SESSION_ENDED : MSG_CONNECTION_LOST;
    },
  });
  openingPrinters.add(client);
  try {
    const summary = await client.connect(selected.id, selected.scope);
    for (const job of summary.jobs) seenJobIds.add(job.id);
    const handle = client.connection;
    if (!handle) throw new NativeRequestError(0, 'CLOSED');
    sessionsStore.add({
      sessionId: handle, label, snapshot: undefined, kind: 'printer', state: 'listening', stateSeq: 1,
      reports: [], edits: new Map(), cursor: {row: 1, col: 1}, link: {state: 'connected'},
      resumability: 'not-resumable', readOnly: false, client,
      nativePrinter: {
        handle: summary.handle, state: summary.state, failure: summary.failure,
        jobs: summary.jobs, evictedJobs: summary.evicted_jobs, lastDecision: summary.last_decision,
        abandonedDecision: summary.abandoned_decision,
      },
      ...(summary.jobs.length > 0 ? {selectedReportId: String(summary.jobs[summary.jobs.length - 1]!.id)} : {}),
      configRef: reference, ...(systemRef === undefined ? {} : {systemRef}),
      ...(meta === undefined ? {} : {meta}),
    });
    workspaceStore.addSession(handle, systemRef);
    return handle;
  } catch (error) {
    await client.close().catch(() => {});
    throw error;
  } finally {
    openingPrinters.delete(client);
  }
}

function focusTab(sessionId: string): void {
  const group = workspaceStore.groups().find(g => g.tabs.includes(sessionId));
  if (!group) return;
  workspaceStore.setActiveTab(group.id, sessionId);
  workspaceStore.focus(group.id);
}

/** Open or focus the associated 5250 printer tab linked to a live display session. */
export async function openAssociatedPrinter(displaySessionId: string): Promise<string | undefined> {
  const display = sessionsStore.get(displaySessionId);
  if (!display || display.nativeAssociatedPrinter?.state !== 'ready') return undefined;
  const {handle, label} = display.nativeAssociatedPrinter;
  const existing = sessionsStore.get(handle);
  if (existing) {
    focusTab(handle);
    return handle;
  }
  if (attachingAssociated.has(handle)) return undefined;
  attachingAssociated.add(handle);
  const parentClient = display.client;
  const seenJobIds = new Set<number>();
  const client = new NativePrinterClient({
    summary(summary) {
      const state = sessionsStore.get(handle);
      if (!state || state.client !== client) return;
      let unseen = 0;
      for (const job of summary.jobs) {
        if (!seenJobIds.has(job.id)) {
          seenJobIds.add(job.id);
          unseen++;
        }
      }
      if (unseen > 0) {
        state.unread = (state.unread ?? 0) + unseen;
      }
      state.nativePrinter = {
        handle: summary.handle, state: summary.state, failure: summary.failure,
        jobs: summary.jobs, evictedJobs: summary.evicted_jobs, lastDecision: summary.last_decision,
        abandonedDecision: summary.abandoned_decision,
      };
      const live = summary.state === 'ready' || summary.state === 'waiting_for_output' || summary.state === 'resolving_output';
      state.state = live ? 'listening' : summary.state === 'failed' ? 'error' : 'stopped';
      state.stateSeq = (state.stateSeq ?? 0) + 1;
      if (!state.selectedReportId && summary.jobs.length > 0) {
        state.selectedReportId = String(summary.jobs[summary.jobs.length - 1]!.id);
      }
    },
    ended(reason) {
      const state = sessionsStore.all.find(s => s.client === client);
      if (!state) return;
      sessionsStore.markLost(state.sessionId, reason === 'closed' ? 'hostEnded' : 'transport');
      state.state = reason === 'closed' ? 'stopped' : 'error';
      state.stateSeq = (state.stateSeq ?? 0) + 1;
      clearContent(state);
      state.notice = reason === 'closed' ? MSG_SESSION_ENDED : MSG_CONNECTION_LOST;
    },
  });
  openingPrinters.add(client);
  try {
    const summary = await client.attach(handle);
    for (const job of summary.jobs) seenJobIds.add(job.id);
    const currentDisplay = sessionsStore.get(displaySessionId);
    if (!currentDisplay || currentDisplay.client !== parentClient
        || currentDisplay.link?.state !== 'connected'
        || currentDisplay.nativeAssociatedPrinter?.state !== 'ready'
        || sessionsStore.get(handle)) {
      await client.close().catch(() => {});
      return undefined;
    }
    sessionsStore.add({
      sessionId: handle, label, snapshot: undefined, kind: 'printer', state: 'listening', stateSeq: 1,
      reports: [], edits: new Map(), cursor: {row: 1, col: 1}, link: {state: 'connected'},
      resumability: 'not-resumable', readOnly: false, client,
      associatedParentId: displaySessionId,
      nativePrinter: {
        handle: summary.handle, state: summary.state, failure: summary.failure,
        jobs: summary.jobs, evictedJobs: summary.evicted_jobs, lastDecision: summary.last_decision,
        abandonedDecision: summary.abandoned_decision,
      },
      ...(summary.jobs.length > 0 ? {selectedReportId: String(summary.jobs[summary.jobs.length - 1]!.id)} : {}),
      ...(display.systemRef === undefined ? {} : {systemRef: display.systemRef}),
    });
    workspaceStore.addSession(handle, display.systemRef);
    return handle;
  } catch (error) {
    await client.close().catch(() => {});
    throw error;
  } finally {
    openingPrinters.delete(client);
    attachingAssociated.delete(handle);
  }
}

/** Return focus from an associated printer tab back to its parent 5250 display tab. */
export function returnToAssociatedDisplay(printerSessionId: string): void {
  const state = sessionsStore.get(printerSessionId);
  if (!state?.associatedParentId) return;
  if (sessionsStore.get(state.associatedParentId)) {
    focusTab(state.associatedParentId);
  }
}

/** Page exit also retires acquisitions that have not yet become a workspace tab. */
export function closeNativeAcquisitions(): void {
  for (const controller of associationPollers.values()) controller.abort();
  associationPollers.clear();
  for (const client of opening) void client.close(true).catch(() => {});
  for (const client of openingPrinters) void client.close(true).catch(() => {});
}

/** All native close paths retire the same tab, content and local view ownership. */
export function retireNativeSession(id: string): void {
  stopAssociationPoll(id);
  const state = sessionsStore.get(id);
  if (!state || (state.client.kind !== 'native' && state.client.kind !== 'native-printer')) return;
  // Retire any attached associated printer tabs owned by this display session.
  for (const child of sessionsStore.all.filter(s => s.associatedParentId === id)) {
    retireNativeSession(child.sessionId);
  }
  void state.client.close().catch(() => {});
  clearContent(state);
  vtStore.remove(id);
  sessionsStore.remove(id); workspaceStore.closeSession(id); viewSettings.clearAll(id);
}

watch(() => authStore.identity, () => {
  closeNativeAcquisitions();
  for (const state of [...sessionsStore.all]) retireNativeSession(state.sessionId);
}, {flush: 'sync'});
