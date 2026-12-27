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
  if (form.color !== undefined) out.color = String(form.color);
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
    : form.sessionType === 'dtaqwatch' ? 'dtaq_watch'
    : form.sessionType === 'msgwatch' ? 'msg_watch'
    : form.sessionType === 'display'
      ? (form.terminal === '3270' ? 'tn3270' : form.terminal === 'vt' ? 'vt' : 'display')
      : undefined;
  if (!kind) {
    throw new NativeRequestError(0, 'UNSUPPORTED_SETTINGS');
  }
  if (previous && previous.kind !== kind) throw new NativeRequestError(0, 'UNSUPPORTED_SETTINGS');

  let display_options: Record<string, unknown> | undefined = previous?.display_options ? {...previous.display_options} : undefined;
  let printer_options: Record<string, unknown> | undefined = previous?.printer_options ? {...previous.printer_options} : undefined;
  let dtaq_watch: Record<string, unknown> | undefined;
  let msg_watch: Record<string, unknown> | undefined;
  let webhook: Record<string, unknown> | undefined;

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
    if (form.deviceNameRetry !== undefined) opts.device_name_retry = form.deviceNameRetry;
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
    if (form.deviceNameRetry !== undefined) {
      opts.device_name_retry = form.deviceNameRetry;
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
    } else if (previous?.printer_options) {
      for (const key of [
        'page_size',
        'font_size',
        'pdf_font_path',
        'pdf_font_name',
        'auto_pdf_dir',
        'auto_print',
        'auto_print_printer',
        'service',
      ] as const) {
        if (previous.printer_options[key] !== undefined) {
          opts[key] = previous.printer_options[key];
        }
      }
    }
    printer_options = Object.keys(opts).length > 0 ? opts : undefined;
  } else if (kind === 'dtaq_watch') {
    display_options = undefined;
    printer_options = undefined;
    if (form.dtaqWatch) {
      const dw: Record<string, unknown> = {
        library: form.dtaqWatch.library,
        name: form.dtaqWatch.name,
      };
      if (form.dtaqWatch.encoding !== undefined) dw.encoding = form.dtaqWatch.encoding;
      if (form.dtaqWatch.key !== undefined) dw.key = form.dtaqWatch.key;
      if (form.dtaqWatch.search !== undefined) dw.search = form.dtaqWatch.search;
      dtaq_watch = dw;
    }
    if (form.webhook) {
      const w: Record<string, unknown> = {url: form.webhook.url};
      if (form.webhook.secret !== undefined && form.webhook.secret !== '') w.secret = form.webhook.secret;
      if (form.webhook.secretEnv !== undefined && form.webhook.secretEnv !== '') w.secret_env = form.webhook.secretEnv;
      if (form.webhook.secretHeader !== undefined && form.webhook.secretHeader !== '') w.secret_header = form.webhook.secretHeader;
      if (form.webhook.timeoutMs !== undefined) w.timeout_ms = form.webhook.timeoutMs;
      if (form.webhook.maxAttempts !== undefined) w.max_attempts = form.webhook.maxAttempts;
      webhook = w;
    }
  } else if (kind === 'msg_watch') {
    display_options = undefined;
    printer_options = undefined;
    if (form.msgWatch) {
      const mw: Record<string, unknown> = {
        library: form.msgWatch.library,
        name: form.msgWatch.name,
      };
      if (form.msgWatch.onlyInquiry !== undefined) mw.only_inquiry = form.msgWatch.onlyInquiry;
      if (form.msgWatch.includeExisting !== undefined) mw.include_existing = form.msgWatch.includeExisting;
      msg_watch = mw;
    }
    if (form.webhook) {
      const w: Record<string, unknown> = {url: form.webhook.url};
      if (form.webhook.secret !== undefined && form.webhook.secret !== '') w.secret = form.webhook.secret;
      if (form.webhook.secretEnv !== undefined && form.webhook.secretEnv !== '') w.secret_env = form.webhook.secretEnv;
      if (form.webhook.secretHeader !== undefined && form.webhook.secretHeader !== '') w.secret_header = form.webhook.secretHeader;
      if (form.webhook.timeoutMs !== undefined) w.timeout_ms = form.webhook.timeoutMs;
      if (form.webhook.maxAttempts !== undefined) w.max_attempts = form.webhook.maxAttempts;
      webhook = w;
    }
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
  if (dtaq_watch !== undefined) next.dtaq_watch = dtaq_watch;
  if (msg_watch !== undefined) next.msg_watch = msg_watch;
  if (webhook !== undefined) next.webhook = webhook;
  if (form.keepAlive !== undefined) next.keep_alive = form.keepAlive;
  if (form.keepAliveOptions !== undefined) next.keep_alive_options = form.keepAliveOptions as Record<string, unknown>;
  if (form.idleTimeout !== undefined) next.idle_timeout = String(form.idleTimeout);
  if (form.connectionHold !== undefined) next.connection_hold = String(form.connectionHold);
  if (form.watermark !== undefined) next.watermark = form.watermark as unknown as Record<string, unknown>;
  if (form.rescueAction !== undefined) next.rescue_action = form.rescueAction;
  if (form.associatedPrinterTimeout !== undefined) next.associated_printer_timeout = form.associatedPrinterTimeout;
  if (form.closeAssociatedPrinterWithLastSession !== undefined) {
    next.close_associated_printer_with_last_session = form.closeAssociatedPrinterWithLastSession;
  }
  if (form.pcCommand !== undefined) {
    const pc: Record<string, unknown> = {};
    if (form.pcCommand.enabled !== undefined) pc.enabled = form.pcCommand.enabled;
    if (form.pcCommand.timeoutMs !== undefined) pc.timeout_ms = form.pcCommand.timeoutMs;
    if (form.pcCommand.cwd !== undefined && form.pcCommand.cwd !== '') pc.cwd = form.pcCommand.cwd;
    if (form.pcCommand.allow !== undefined) pc.allow = form.pcCommand.allow;
    next.pc_command = pc;
  }
  if (form.autoStart !== undefined) next.auto_start = form.autoStart;
  return next;
}

function parseTimeoutValue(value: number | string | undefined): IdleTimeout | undefined {
  if (value === undefined) return undefined;
  if (value === 'never') return 'never';
  if (typeof value === 'number' && Number.isFinite(value)) return value;
  if (typeof value === 'string' && /^\d+$/.test(value)) return Number(value);
  return undefined;
}

function parseColorValue(value: number | string | null | undefined): number | undefined {
  if (typeof value === 'number' && Number.isInteger(value)) return value;
  if (typeof value === 'string' && /^\d+$/.test(value)) return Number(value);
  return undefined;
}

/** Keep the original card/list/tab fields and avoid turning their type into a server compatibility API. */
export function settingsForVue(settings: NativeSettings, scope: NativeScope): {systems: PublicSystem[]; sessions: PublicSession[]} {
  const ref = (id: string) => settingsRef(scope, id);
  return {
    systems: settings.configuration.systems.map(system => {
      const color = parseColorValue(system.color);
      return {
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
        ...(color !== undefined ? {color} : {}),
        ...(typeof system.signon_user === 'string' && system.signon_user !== '' ? {signonUser: system.signon_user} : {}),
      };
    }),
    sessions: settings.configuration.sessions.map(session => {
      const disp = session.display_options;
      const tn5250Opts = session.kind === 'display' && disp?.protocol === 'tn5250'
        ? disp as {
            associated_printer?: {kind?: string; name?: string; session?: string};
            enhanced?: boolean;
            screen_size?: '24x80' | '27x132';
            katakana_variant?: 'katakana' | 'katakana-ex';
            device_name_retry?: boolean;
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
            device_name_retry?: boolean;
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
      const assocPrinterTimeout = typeof session.associated_printer_timeout === 'number'
        ? session.associated_printer_timeout
        : typeof tn5250Opts?.associated_printer_timeout === 'number'
          ? tn5250Opts.associated_printer_timeout
          : undefined;
      const closeAssocPrinter = typeof session.close_associated_printer_with_last_session === 'boolean'
        ? session.close_associated_printer_with_last_session
        : typeof tn5250Opts?.close_associated_printer_with_last_session === 'boolean'
          ? tn5250Opts.close_associated_printer_with_last_session
          : undefined;
      const rawRescue = session.rescue_action ?? prtOpts?.rescue_action;
      const rescueAction = rawRescue === 'hold' || rawRescue === 'delete' ? rawRescue : undefined;
      const deviceNameRetry = typeof session.device_name_retry === 'boolean'
        ? session.device_name_retry
        : typeof tn5250Opts?.device_name_retry === 'boolean'
          ? tn5250Opts.device_name_retry
          : typeof prtOpts?.device_name_retry === 'boolean'
            ? prtOpts.device_name_retry
            : undefined;
      const idleTimeout = parseTimeoutValue(session.idle_timeout);
      const connectionHold = parseTimeoutValue(session.connection_hold);
      let pcCommand: PublicSession['pcCommand'] | undefined;
      if (session.pc_command) {
        const rawPc = session.pc_command;
        const pc: NonNullable<PublicSession['pcCommand']> = {
          ...(typeof rawPc.enabled === 'boolean' ? {enabled: rawPc.enabled} : {}),
          ...(typeof rawPc.timeout_ms === 'number'
            ? {timeoutMs: rawPc.timeout_ms}
            : typeof rawPc.timeoutMs === 'number'
              ? {timeoutMs: rawPc.timeoutMs}
              : {}),
          ...(typeof rawPc.cwd === 'string' && rawPc.cwd !== '' ? {cwd: rawPc.cwd} : {}),
          ...(Array.isArray(rawPc.allow) && rawPc.allow.every(a => typeof a === 'string') ? {allow: rawPc.allow} : {}),
        };
        if (Object.keys(pc).length > 0) pcCommand = pc;
      }

      let dtaqWatch: PublicSession['dtaqWatch'] | undefined;
      if (session.kind === 'dtaq_watch' && session.dtaq_watch) {
        const raw = session.dtaq_watch;
        if (typeof raw.library === 'string' && typeof raw.name === 'string') {
          dtaqWatch = {
            library: raw.library,
            name: raw.name,
            ...(raw.encoding === 'utf8' || raw.encoding === 'base64' || raw.encoding === 'ebcdic' ? {encoding: raw.encoding} : {}),
            ...(typeof raw.key === 'string' ? {key: raw.key} : {}),
            ...(raw.search === 'EQ' || raw.search === 'NE' || raw.search === 'LT' || raw.search === 'LE' || raw.search === 'GT' || raw.search === 'GE' ? {search: raw.search} : {}),
          };
        }
      }
      let msgWatch: PublicSession['msgWatch'] | undefined;
      if (session.kind === 'msg_watch' && session.msg_watch) {
        const raw = session.msg_watch;
        if (typeof raw.library === 'string' && typeof raw.name === 'string') {
          const onlyInquiry = typeof raw.only_inquiry === 'boolean'
            ? raw.only_inquiry
            : typeof raw.onlyInquiry === 'boolean'
              ? raw.onlyInquiry
              : undefined;
          const includeExisting = typeof raw.include_existing === 'boolean'
            ? raw.include_existing
            : typeof raw.includeExisting === 'boolean'
              ? raw.includeExisting
              : undefined;
          msgWatch = {
            library: raw.library,
            name: raw.name,
            ...(onlyInquiry !== undefined ? {onlyInquiry} : {}),
            ...(includeExisting !== undefined ? {includeExisting} : {}),
          };
        }
      }
      let webhook: PublicSession['webhook'] | undefined;
      if ((session.kind === 'dtaq_watch' || session.kind === 'msg_watch') && session.webhook) {
        const raw = session.webhook;
        if (typeof raw.url === 'string' && raw.url !== '') {
          const secretEnv = typeof raw.secret_env === 'string' && raw.secret_env !== ''
            ? raw.secret_env
            : typeof raw.secretEnv === 'string' && raw.secretEnv !== ''
              ? raw.secretEnv
              : undefined;
          const secretHeader = typeof raw.secret_header === 'string' && raw.secret_header !== ''
            ? raw.secret_header
            : typeof raw.secretHeader === 'string' && raw.secretHeader !== ''
              ? raw.secretHeader
              : undefined;
          const timeoutMs = typeof raw.timeout_ms === 'number'
            ? raw.timeout_ms
            : typeof raw.timeoutMs === 'number'
              ? raw.timeoutMs
              : undefined;
          const maxAttempts = typeof raw.max_attempts === 'number'
            ? raw.max_attempts
            : typeof raw.maxAttempts === 'number'
              ? raw.maxAttempts
              : undefined;
          const hasSecret = raw.has_secret === true || raw.hasSecret === true || (typeof raw.secret === 'string' && raw.secret !== '');
          webhook = {
            url: raw.url,
            hasSecret,
            ...(secretEnv !== undefined ? {secretEnv} : {}),
            ...(secretHeader !== undefined ? {secretHeader} : {}),
            ...(timeoutMs !== undefined ? {timeoutMs} : {}),
            ...(maxAttempts !== undefined ? {maxAttempts} : {}),
          };
        }
      }

      const sessionType: PublicSession['sessionType'] = session.kind === 'printer'
        ? 'printer'
        : session.kind === 'dtaq_watch'
          ? 'dtaqwatch'
          : session.kind === 'msg_watch'
            ? 'msgwatch'
            : 'display';

      return {
        ref: ref(session.id),
        name: session.label,
        system: ref(session.system),
        sessionType,
        ...(sessionType !== 'display' ? {} : {terminal: session.kind === 'display' ? '5250' as const : session.kind === 'tn3270' ? '3270' as const : 'vt' as const}),
        ...(session.ccsid === null ? {} : {ccsid: session.ccsid}),
        ...(session.device === null ? {} : {deviceName: session.device}),
        ...(tn5250Opts?.enhanced ? {enhanced: true} : {}),
        ...(tn5250Opts?.screen_size === '24x80' || tn5250Opts?.screen_size === '27x132' ? {screenSize: tn5250Opts.screen_size} : {}),
        ...(tn5250Opts?.katakana_variant === 'katakana' || tn5250Opts?.katakana_variant === 'katakana-ex' ? {katakanaVariant: tn5250Opts.katakana_variant} : {}),
        ...(assocPrinterTimeout !== undefined ? {associatedPrinterTimeout: assocPrinterTimeout} : {}),
        ...(closeAssocPrinter !== undefined ? {closeAssociatedPrinterWithLastSession: closeAssocPrinter} : {}),
        ...(assoc?.kind === 'device' && typeof assoc.name === 'string' ? {associatedPrinter: assoc.name} : {}),
        ...(assoc?.kind === 'session' && typeof assoc.session === 'string' ? {associatedPrinterSession: ref(assoc.session)} : {}),
        ...(model3270 !== undefined ? {model3270} : {}),
        ...(vtEncoding !== undefined ? {vtEncoding} : {}),
        ...(typeof prtOpts?.transform_to === 'string' && prtOpts.transform_to !== '' ? {transformTo: prtOpts.transform_to} : {}),
        ...(rescueAction !== undefined ? {rescueAction} : {}),
        ...(typeof prtOpts?.service === 'boolean' ? {service: prtOpts.service} : {}),
        ...(hasOutput ? {hasOutput: true} : {}),
        ...(printer !== undefined ? {printer} : {}),
        ...(pcCommand !== undefined ? {pcCommand} : {}),
        ...(dtaqWatch !== undefined ? {dtaqWatch} : {}),
        ...(msgWatch !== undefined ? {msgWatch} : {}),
        ...(webhook !== undefined ? {webhook} : {}),
        ...(deviceNameRetry !== undefined ? {deviceNameRetry} : {}),
        ...(typeof session.keep_alive === 'boolean' ? {keepAlive: session.keep_alive} : {}),
        ...(session.keep_alive_options ? {keepAliveOptions: session.keep_alive_options as NonNullable<PublicSession['keepAliveOptions']>} : {}),
        ...(idleTimeout !== undefined ? {idleTimeout} : {}),
        ...(connectionHold !== undefined ? {connectionHold} : {}),
        ...(session.watermark ? {watermark: session.watermark as unknown as Watermark} : {}),
        ...(typeof session.auto_start === 'boolean' ? {autoStart: session.auto_start} : {}),
      };
    }),
  };
}
