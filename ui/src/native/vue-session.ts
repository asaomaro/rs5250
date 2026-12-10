/** Keep the original Vue workspace/store lifetime; replace only the native connection boundary. */
import {NativeTerminalClient} from './terminal-client.js';
import {watch} from 'vue';
import {NativeRequestError} from './api.js';
import {parseSettingsRef} from './settings.js';
import {screenForVue} from './screen.js';
import {screenFor3270, vtFrameForVue} from './frame.js';
import {sessionsStore, type SessionMeta, type SessionState} from '../stores/sessions.js';
import {vtStore} from '../stores/vt.js';
import {authStore} from '../stores/auth.js';
import {viewSettings} from '../stores/viewSettings.js';
import {workspaceStore} from '../stores/workspace.js';
import {MSG_CONNECTION_LOST, MSG_SESSION_ENDED, MSG_NATIVE_DISPLAY_CHANGED} from '../composables/opMessages.js';

const opening = new Set<NativeTerminalClient>();

function clearContent(state: Pick<SessionState, 'snapshot' | 'edits' | 'nativeCompletions' | 'nativeView' | 'nativeFrame' | 'wire' | 'eitherDbcsOn' | 'awaitingFieldExit' | 'busy' | 'loading'>): void {
  state.snapshot = undefined; state.edits.clear();
  delete state.nativeCompletions; delete state.nativeView; delete state.nativeFrame; delete state.wire; delete state.eitherDbcsOn; delete state.awaitingFieldExit;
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
      if (state.nativeView?.version === view.version) {
        state.nativeView = view;
        if (state.snapshot) {
          if (view.message_waiting) state.snapshot.messageWaiting = true;
          else delete state.snapshot.messageWaiting;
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
      if (state.nativeFrame?.version === frame.version && state.nativeFrame?.input_version === frame.input_version) return;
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
      sessionsStore.add({sessionId: handle, label, snapshot, nativeView: payload.view,
        edits: new Map(), cursor: snapshot.cursor, link: {state: 'connected'},
        resumability: 'not-resumable', readOnly: false, ccsid: payload.view.ccsid, client,
        configRef: reference, ...(systemRef === undefined ? {} : {systemRef}),
        ...(meta === undefined ? {} : {meta}),
      });
    } else if (payload.protocol === 'tn3270') {
      const snapshot = screenFor3270(handle, payload.frame);
      sessionsStore.add({sessionId: handle, label, snapshot, nativeFrame: payload.frame,
        edits: new Map(), cursor: snapshot.cursor, link: {state: 'connected'},
        resumability: 'not-resumable', readOnly: false, client,
        configRef: reference, ...(systemRef === undefined ? {} : {systemRef}),
        meta: {...meta, host: meta?.host ?? '', terminal: '3270'},
      });
    } else {
      vtStore.create(handle, vtFrameForVue(payload.frame), {encoding: meta?.vtEncoding ?? 'utf-8', ibmI: false, hostEchoes: true});
      sessionsStore.add({sessionId: handle, label, snapshot: undefined, nativeFrame: payload.frame,
        edits: new Map(), cursor: {row: 1, col: 1}, link: {state: 'connected'},
        resumability: 'not-resumable', readOnly: false, client,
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

/** Page exit also retires acquisitions that have not yet become a workspace tab. */
export function closeNativeAcquisitions(): void {
  for (const client of opening) void client.close(true).catch(() => {});
}

/** All native close paths retire the same tab, content and local view ownership. */
export function retireNativeSession(id: string): void {
  const state = sessionsStore.get(id);
  if (!state || state.client.kind !== 'native') return;
  void state.client.close().catch(() => {});
  clearContent(state);
  vtStore.remove(id);
  sessionsStore.remove(id); workspaceStore.closeSession(id); viewSettings.clearAll(id);
}

watch(() => authStore.identity, () => {
  closeNativeAcquisitions();
  for (const state of [...sessionsStore.all]) retireNativeSession(state.sessionId);
}, {flush: 'sync'});
