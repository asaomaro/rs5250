/** The existing Vue menus use their internal view model; only native resources cross HTTP. */
import type {PublicSystem, PublicSession, Watermark, IdleTimeout} from '@ts5250/server';
import {NativeRequestError, type NativeScope, type NativeSettings, type NativeSystem, type NativeSession} from './api.js';
import type {SystemForm, SessionConfigForm} from '../stores/systems.js';

export function settingsRef(scope: NativeScope, id: string): string { return scope + ':' + id; }

export function parseSettingsRef(value: string): {scope: NativeScope; id: string} | undefined {
  const match = /^(personal|shared):([A-Za-z0-9_-]{1,64})$/.exec(value);
  if (!match) return undefined;
  return {scope: match[1] as NativeScope, id: match[2]!};
}

function vtEncodingFromNative(value: unknown): PublicSession['vtEncoding'] | undefined {
  if (value === 'utf8' || value === 'utf-8') return 'utf-8';
  if (value === 'shift_jis') return 'shift_jis';
  if (value === 'euc_jp' || value === 'euc-jp') return 'euc-jp';
  return undefined;
}

function vtEncodingToNative(value: SessionConfigForm['vtEncoding']): 'utf8' | 'shift_jis' | 'euc_jp' {
  if (value === 'shift_jis') return 'shift_jis';
  if (value === 'euc-jp') return 'euc_jp';
  return 'utf8';
}

/** Build a NativeSystem payload from Vue SystemForm, round-tripping all default fields. */
export function systemToNative(id: string, form: SystemForm, previous?: NativeSystem): NativeSystem {
  const out: NativeSystem = {
    id,
    label: form.name,
    endpoint: {
      host: form.host,
      port: form.port ?? (form.tls ? 992 : 23),
      security: form.tls ? 'tls' : 'plaintext',
    },
  };
  if (form.ccsid !== undefined) out.ccsid = form.ccsid;
  if (form.spoolCcsid !== undefined) out.spool_ccsid = form.spoolCcsid;
  if (form.katakanaVariant !== undefined) out.katakana_variant = form.katakanaVariant;
  if (form.ifsPath !== undefined && form.ifsPath !== '') out.ifs_path = form.ifsPath;
  if (form.sqlInitial !== undefined && form.sqlInitial !== '') out.sql_initial = form.sqlInitial;
  if (form.color !== undefined) out.color = form.color;
  if (form.signonUser !== undefined && form.signonUser !== '') out.signon_user = form.signonUser;
  const autoSignon = form.autoSignon ?? (form.password ? true : previous?.auto_signon);
  if (autoSignon) out.auto_signon = true;
  return out;
}

/** Build a NativeSession payload from Vue SessionConfigForm, round-tripping all protocol and printer options. */
export function sessionToNative(
  id: string,
  system: string,
  scope: NativeScope,
  form: SessionConfigForm,
  previous?: NativeSession,
): NativeSession {
  const kind: NativeSession['kind'] | undefined = form.sessionType === 'printer' ? 'printer'
    : form.sessionType === 'display'
      ? (form.terminal === '3270' ? 'tn3270' : form.terminal === 'vt' ? 'vt' : 'display')
      : undefined;
  if (!kind || form.pcCommand || form.webhook || form.dtaqWatch || form.msgWatch) {
    throw new NativeRequestError(0, 'UNSUPPORTED_SETTINGS');
  }
  if (previous && previous.kind !== kind) throw new NativeRequestError(0, 'UNSUPPORTED_SETTINGS');

  let display_options: Record<string, unknown> | undefined = previous?.display_options ? {...previous.display_options} : undefined;
  let printer_options: Record<string, unknown> | undefined = previous?.printer_options ? {...previous.printer_options} : undefined;

  if (kind === 'display') {
    const device = form.associatedPrinter?.trim();
    const sessionRef = form.associatedPrinterSession?.trim();
    if (device && sessionRef) throw new NativeRequestError(0, 'UNSUPPORTED_SETTINGS');
    let associated_printer: Record<string, unknown> | undefined;
    if (sessionRef) {
      const parsed = parseSettingsRef(sessionRef);
      if (!parsed || parsed.scope !== scope) throw new NativeRequestError(0, 'UNSUPPORTED_SETTINGS');
      associated_printer = {kind: 'session', session: parsed.id};
    } else if (device) {
      associated_printer = {kind: 'device', name: device};
    }
    const opts: Record<string, unknown> = {protocol: 'tn5250'};
    if (associated_printer) opts.associated_printer = associated_printer;
    if (form.enhanced) opts.enhanced = true;
    if (form.screenSize !== undefined) opts.screen_size = form.screenSize;
    if (form.katakanaVariant !== undefined) opts.katakana_variant = form.katakanaVariant;
    if (form.associatedPrinterTimeout !== undefined) opts.associated_printer_timeout = form.associatedPrinterTimeout;
    if (form.closeAssociatedPrinterWithLastSession !== undefined) {
      opts.close_associated_printer_with_last_session = form.closeAssociatedPrinterWithLastSession;
    }
    display_options = Object.keys(opts).length > 1 ? opts : undefined;
    printer_options = undefined;
  } else if (kind === 'tn3270') {
    if (form.associatedPrinter || form.associatedPrinterSession || form.enhanced) {
      throw new NativeRequestError(0, 'UNSUPPORTED_SETTINGS');
    }
    const prevHostProfile = previous?.display_options?.protocol === 'tn3270'
      ? previous.display_options.host_profile
      : undefined;
    const opts: Record<string, unknown> = {
      protocol: 'tn3270',
      model: form.model3270 ?? 2,
      ...(prevHostProfile !== undefined ? {host_profile: prevHostProfile} : {}),
    };
    display_options = opts;
    printer_options = undefined;
  } else if (kind === 'vt') {
    if (form.associatedPrinter || form.associatedPrinterSession || form.enhanced) {
      throw new NativeRequestError(0, 'UNSUPPORTED_SETTINGS');
    }
    const prevVt = previous?.display_options?.protocol === 'vt' ? previous.display_options : undefined;
    const opts: Record<string, unknown> = {
      protocol: 'vt',
      ...(typeof prevVt?.rows === 'number' ? {rows: prevVt.rows} : {}),
      ...(typeof prevVt?.columns === 'number' ? {columns: prevVt.columns} : {}),
      encoding: vtEncodingToNative(form.vtEncoding),
      ...(prevVt?.host_profile !== undefined ? {host_profile: prevVt.host_profile} : {}),
    };
    display_options = opts;
    printer_options = undefined;
  } else if (kind === 'printer') {
    if (form.associatedPrinter || form.associatedPrinterSession || form.enhanced) {
      throw new NativeRequestError(0, 'UNSUPPORTED_SETTINGS');
    }
    display_options = undefined;
    const opts: Record<string, unknown> = {};
    if (previous?.printer_options?.output_mode !== undefined) {
      opts.output_mode = previous.printer_options.output_mode;
    }
    if (form.transformTo !== undefined && form.transformTo !== '') {
      opts.transform_to = form.transformTo;
    }
    if (form.rescueAction !== undefined) {
      opts.rescue_action = form.rescueAction;
    }
    const p = form.printer;
    if (p) {
      if (p.service !== undefined) opts.service = p.service;
      if (p.autoPdfDir !== undefined && p.autoPdfDir !== '') opts.auto_pdf_dir = p.autoPdfDir;
      const autoPrintPrinter = p.autoPrintPrinter ?? p.autoPrint;
      if (autoPrintPrinter !== undefined && autoPrintPrinter !== '') {
        opts.auto_print = true;
        opts.auto_print_printer = autoPrintPrinter;
      } else if (p.autoPrint !== undefined && p.autoPrint === '') {
        opts.auto_print = false;
      }
      if (p.pageSize !== undefined && p.pageSize !== '') opts.page_size = p.pageSize;
      if (p.fontSize !== undefined) opts.font_size = p.fontSize;
      if (p.pdfFontPath !== undefined && p.pdfFontPath !== '') opts.pdf_font_path = p.pdfFontPath;
      if (p.pdfFontName !== undefined && p.pdfFontName !== '') opts.pdf_font_name = p.pdfFontName;
    }
    printer_options = Object.keys(opts).length > 0 ? opts : undefined;
  }

  const next: NativeSession = {
    id,
    label: form.name,
    system,
    kind,
    ccsid: form.ccsid ?? null,
    device: form.deviceName || null,
  };
  if (display_options !== undefined) next.display_options = display_options;
  if (printer_options !== undefined) next.printer_options = printer_options;
  if (form.deviceNameRetry !== undefined) next.device_name_retry = form.deviceNameRetry;
  if (form.keepAlive !== undefined) next.keep_alive = form.keepAlive;
  if (form.keepAliveOptions !== undefined) next.keep_alive_options = form.keepAliveOptions as Record<string, unknown>;
  if (form.idleTimeout !== undefined) next.idle_timeout = form.idleTimeout;
  if (form.connectionHold !== undefined) next.connection_hold = form.connectionHold;
  if (form.watermark !== undefined) next.watermark = form.watermark as unknown as Record<string, unknown>;
  if (form.autoStart !== undefined) next.auto_start = form.autoStart;
  return next;
}

/** Keep the original card/list/tab fields and avoid turning their type into a server compatibility API. */
export function settingsForVue(settings: NativeSettings, scope: NativeScope): {systems: PublicSystem[]; sessions: PublicSession[]} {
  const ref = (id: string) => settingsRef(scope, id);
  return {
    systems: settings.configuration.systems.map(system => ({
      ref: ref(system.id),
      name: system.label,
      host: system.endpoint.host,
      port: system.endpoint.port,
      tls: system.endpoint.security === 'tls',
      autoSignon: system.auto_signon ?? false,
      ...(typeof system.ccsid === 'number' ? {ccsid: system.ccsid} : {}),
      ...(typeof system.spool_ccsid === 'number' ? {spoolCcsid: system.spool_ccsid} : {}),
      ...(system.katakana_variant === 'katakana' || system.katakana_variant === 'katakana-ex' ? {katakanaVariant: system.katakana_variant} : {}),
      ...(typeof system.ifs_path === 'string' && system.ifs_path !== '' ? {ifsPath: system.ifs_path} : {}),
      ...(typeof system.sql_initial === 'string' && system.sql_initial !== '' ? {sqlInitial: system.sql_initial} : {}),
      ...(typeof system.color === 'number' ? {color: system.color} : {}),
      ...(typeof system.signon_user === 'string' && system.signon_user !== '' ? {signonUser: system.signon_user} : {}),
    })),
    sessions: settings.configuration.sessions.map(session => {
      const disp = session.display_options;
      const tn5250Opts = session.kind === 'display' && disp?.protocol === 'tn5250'
        ? disp as {
            associated_printer?: {kind?: string; name?: string; session?: string};
            enhanced?: boolean;
            screen_size?: '24x80' | '27x132';
            katakana_variant?: 'katakana' | 'katakana-ex';
            associated_printer_timeout?: number;
            close_associated_printer_with_last_session?: boolean;
          }
        : undefined;
      const tn3270Opts = session.kind === 'tn3270' && disp?.protocol === 'tn3270'
        ? disp as {model?: number; host_profile?: string}
        : undefined;
      const vtOpts = session.kind === 'vt' && disp?.protocol === 'vt'
        ? disp as {encoding?: string; host_profile?: string}
        : undefined;
      const prtOpts = session.kind === 'printer' && session.printer_options
        ? session.printer_options as {
            transform_to?: string;
            rescue_action?: 'hold' | 'delete';
            service?: boolean;
            auto_pdf_dir?: string;
            auto_print?: boolean | string;
            auto_print_printer?: string;
            page_size?: string;
            font_size?: number;
            pdf_font_path?: string;
            pdf_font_name?: string;
          }
        : undefined;

      const assoc = tn5250Opts?.associated_printer;
      const vtEncoding = vtEncodingFromNative(vtOpts?.encoding);
      const model3270 = typeof tn3270Opts?.model === 'number'
        ? (tn3270Opts.model as PublicSession['model3270'])
        : undefined;

      let printer: PublicSession['printer'] | undefined;
      if (prtOpts) {
        const autoPrintStr = typeof prtOpts.auto_print_printer === 'string' && prtOpts.auto_print_printer !== ''
          ? prtOpts.auto_print_printer
          : typeof prtOpts.auto_print === 'string' && prtOpts.auto_print !== ''
            ? prtOpts.auto_print
            : undefined;
        const p: NonNullable<PublicSession['printer']> = {
          ...(typeof prtOpts.service === 'boolean' ? {service: prtOpts.service} : {}),
          ...(typeof prtOpts.auto_pdf_dir === 'string' && prtOpts.auto_pdf_dir !== '' ? {autoPdfDir: prtOpts.auto_pdf_dir} : {}),
          ...(autoPrintStr !== undefined ? {autoPrint: autoPrintStr} : {}),
          ...(typeof prtOpts.page_size === 'string' && prtOpts.page_size !== '' ? {pageSize: prtOpts.page_size} : {}),
          ...(typeof prtOpts.font_size === 'number' ? {fontSize: prtOpts.font_size} : {}),
          ...(typeof prtOpts.pdf_font_path === 'string' && prtOpts.pdf_font_path !== '' ? {pdfFontPath: prtOpts.pdf_font_path} : {}),
          ...(typeof prtOpts.pdf_font_name === 'string' && prtOpts.pdf_font_name !== '' ? {pdfFontName: prtOpts.pdf_font_name} : {}),
        };
        if (Object.keys(p).length > 0) printer = p;
      }

      const hasOutput = printer !== undefined && Boolean(printer.autoPdfDir || printer.autoPrint);

      return {
        ref: ref(session.id),
        name: session.label,
        system: ref(session.system),
        sessionType: session.kind === 'printer' ? 'printer' as const : 'display' as const,
        ...(session.kind === 'printer' ? {} : {terminal: session.kind === 'display' ? '5250' as const : session.kind === 'tn3270' ? '3270' as const : 'vt' as const}),
        ...(session.ccsid === null ? {} : {ccsid: session.ccsid}),
        ...(session.device === null ? {} : {deviceName: session.device}),
        ...(tn5250Opts?.enhanced ? {enhanced: true} : {}),
        ...(tn5250Opts?.screen_size === '24x80' || tn5250Opts?.screen_size === '27x132' ? {screenSize: tn5250Opts.screen_size} : {}),
        ...(tn5250Opts?.katakana_variant === 'katakana' || tn5250Opts?.katakana_variant === 'katakana-ex' ? {katakanaVariant: tn5250Opts.katakana_variant} : {}),
        ...(typeof tn5250Opts?.associated_printer_timeout === 'number' ? {associatedPrinterTimeout: tn5250Opts.associated_printer_timeout} : {}),
        ...(typeof tn5250Opts?.close_associated_printer_with_last_session === 'boolean' ? {closeAssociatedPrinterWithLastSession: tn5250Opts.close_associated_printer_with_last_session} : {}),
        ...(assoc?.kind === 'device' && typeof assoc.name === 'string' ? {associatedPrinter: assoc.name} : {}),
        ...(assoc?.kind === 'session' && typeof assoc.session === 'string' ? {associatedPrinterSession: ref(assoc.session)} : {}),
        ...(model3270 !== undefined ? {model3270} : {}),
        ...(vtEncoding !== undefined ? {vtEncoding} : {}),
        ...(typeof prtOpts?.transform_to === 'string' && prtOpts.transform_to !== '' ? {transformTo: prtOpts.transform_to} : {}),
        ...(prtOpts?.rescue_action === 'hold' || prtOpts?.rescue_action === 'delete' ? {rescueAction: prtOpts.rescue_action} : {}),
        ...(typeof prtOpts?.service === 'boolean' ? {service: prtOpts.service} : {}),
        ...(hasOutput ? {hasOutput: true} : {}),
        ...(printer !== undefined ? {printer} : {}),
        ...(typeof session.device_name_retry === 'boolean' ? {deviceNameRetry: session.device_name_retry} : {}),
        ...(typeof session.keep_alive === 'boolean' ? {keepAlive: session.keep_alive} : {}),
        ...(session.keep_alive_options ? {keepAliveOptions: session.keep_alive_options as NonNullable<PublicSession['keepAliveOptions']>} : {}),
        ...(session.idle_timeout !== undefined ? {idleTimeout: session.idle_timeout as IdleTimeout} : {}),
        ...(session.connection_hold !== undefined ? {connectionHold: session.connection_hold} : {}),
        ...(session.watermark ? {watermark: session.watermark as unknown as Watermark} : {}),
        ...(typeof session.auto_start === 'boolean' ? {autoStart: session.auto_start} : {}),
      };
    }),
  };
}
