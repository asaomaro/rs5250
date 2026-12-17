/** The existing Vue menus use their internal view model; only native resources cross HTTP. */
import type {PublicSystem, PublicSession} from '@ts5250/server';
import type {NativeScope, NativeSettings} from './api.js';

export function settingsRef(scope: NativeScope, id: string): string { return scope + ':' + id; }

export function parseSettingsRef(value: string): {scope: NativeScope; id: string} | undefined {
  const match = /^(personal|shared):([A-Za-z0-9_-]{1,64})$/.exec(value);
  if (!match) return undefined;
  return {scope: match[1] as NativeScope, id: match[2]!};
}

/** Keep the original card/list/tab fields and avoid turning their type into a server compatibility API. */
export function settingsForVue(settings: NativeSettings, scope: NativeScope): {systems: PublicSystem[]; sessions: PublicSession[]} {
  const ref = (id: string) => settingsRef(scope, id);
  return {
    systems: settings.configuration.systems.map(system => ({
      ref: ref(system.id), name: system.label, host: system.endpoint.host,
      port: system.endpoint.port, tls: system.endpoint.security === 'tls',
      // Native stored credentials are a separate authority resource; presence is not auto-signon.
      autoSignon: false,
    })),
    sessions: settings.configuration.sessions.map(session => {
      const tn5250Opts = session.kind === 'display' && session.display_options?.protocol === 'tn5250'
        ? session.display_options as {associated_printer?: {kind?: string; name?: string; session?: string}; enhanced?: boolean}
        : undefined;
      const assoc = tn5250Opts?.associated_printer;
      return {
        ref: ref(session.id), name: session.label, system: ref(session.system),
        sessionType: session.kind === 'printer' ? 'printer' as const : 'display' as const,
        ...(session.kind === 'printer' ? {} : {terminal: session.kind === 'display' ? '5250' as const : session.kind === 'tn3270' ? '3270' as const : 'vt' as const}),
        ...(session.ccsid === null ? {} : {ccsid: session.ccsid}),
        ...(session.device === null ? {} : {deviceName: session.device}),
        ...(tn5250Opts?.enhanced ? {enhanced: true} : {}),
        ...(assoc?.kind === 'device' && typeof assoc.name === 'string' ? {associatedPrinter: assoc.name} : {}),
        ...(assoc?.kind === 'session' && typeof assoc.session === 'string' ? {associatedPrinterSession: ref(assoc.session)} : {}),
      };
    }),
  };
}
