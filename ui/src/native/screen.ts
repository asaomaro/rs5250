/** Project sanitized native publications into the existing ScreenGrid props, without decoding host bytes. */
import type {Cell, Field, GuiConstructs, GuiGridLine, GuiScrollBar, GuiSelectionField, GuiWindow, ScreenSnapshot, ScreenColor} from '@ts5250/tn5250';
import {rawSentinel} from '@ts5250/tn5250/browser';
import {SI_MARK, SO_MARK} from '@ts5250/tn5250/edit/fieldValidate';
import {NativeRequestError} from './api.js';

type ObjectValue = Record<string, unknown>;
export interface NativeField {
  start: number; length: number; input_length: number;
  character_mode: string; bypass: boolean; hidden: boolean; modified: boolean;
  word_wrap: boolean; either_active: boolean; exit_ready: boolean;
  dup_enabled: boolean; auto_enter: boolean; field_exit_required: boolean;
  requires_field_exit: boolean; adjust: string | null; monocase: boolean;
  mandatory_enter: boolean; dbcs: 'none' | 'only' | 'pure' | 'either' | 'open';
  continued: 'first' | 'middle' | 'last' | null;
  progression: number | null; sequential_progression: boolean;
  unicode_ccsid: number | null; maximum_return_bytes: number | null;
  self_check: 'mod10' | 'mod11' | null;
}
export type NativeGridEdge = [number, 'top' | 'bottom' | 'left' | 'right', [number, number] | null];
export interface NativeWindow {
  origin: number; width: number; depth: number; active: boolean;
  title: [number, number] | null; footer: [number, number] | null;
}
export interface NativeChoice {
  origin: number; text_start: number; text_length: number;
  available: boolean; selected: boolean; focused: boolean;
}
export interface NativeBarCell { at: number; click: boolean; drag: boolean; }
export interface NativeBar { cells: (NativeBarCell | null)[]; }
export interface NativeSelection {
  kind: 'single' | 'multiple' | 'menu' | 'button';
  choices: NativeChoice[];
  bar: NativeBar | null;
}
export interface NativeView {
  ccsid: number;
  version: string; rows: 24 | 27; cols: 80 | 132;
  cells: [string | null, number, number, number][];
  cell_kinds: string[]; fields: NativeField[];
  cursor: number | null; caret_position: number; locked: boolean; insert: boolean;
  home: number; cursor_input_only: boolean; command_attention: number[];
  sysreq: boolean; error_message: boolean; message_waiting: boolean; alarm_count: number;
  grid: NativeGridEdge[]; windows: NativeWindow[]; selections: NativeSelection[]; scrollbars: NativeBar[];
}
const COLORS: ScreenColor[] = ['green', 'white', 'red', 'turquoise', 'yellow', 'pink', 'blue'];
const KINDS = new Set(['masked', 'null', 'glyph', 'wide', 'trail', 'attribute', 'shift_out', 'shift_in', 'unmappable', 'control']);
function invalid(): never { throw new NativeRequestError(0, 'INVALID_REPLY'); }
function object(value: unknown): ObjectValue {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return invalid();
  return value as ObjectValue;
}
function number(value: unknown, max: number): number {
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < 0 || value > max) return invalid();
  return value;
}
function boolean(value: unknown): boolean { if (typeof value !== 'boolean') return invalid(); return value; }
function enumeration<const T extends string>(value: unknown, choices: readonly T[]): T {
  if (typeof value !== 'string' || !choices.includes(value as T)) return invalid();
  return value as T;
}
function array(value: unknown): unknown[] { if (!Array.isArray(value)) return invalid(); return value; }

/** Check publication geometry before allocating the matrix the original Vue component reads. */
export function nativeView(value: unknown): NativeView {
  const row = object(value);
  const rows = number(row.rows, 27), cols = number(row.cols, 132);
  if (!((rows === 24 && cols === 80) || (rows === 27 && cols === 132))) return invalid();
  if (typeof row.version !== 'string' || !/^\d+$/.test(row.version)) return invalid();
  const size = rows * cols;
  const cells = array(row.cells).map(value => {
    const cell = array(value);
    if (cell.length !== 4 || !(cell[0] === null || (typeof cell[0] === 'string' && [...cell[0]].length === 1))) return invalid();
    const width = number(cell[1], 4);
    if (![0, 1, 2, 4].includes(width)) return invalid();
    return [cell[0], width, number(cell[2], 6), number(cell[3], 15)] as [string | null, number, number, number];
  });
  const cell_kinds = array(row.cell_kinds).map(value => {
    if (typeof value !== 'string' || !KINDS.has(value)) return invalid();
    return value;
  });
  if (cells.length !== size || cell_kinds.length !== size) return invalid();
  const fields = array(row.fields).map(value => {
    const f = object(value), start = number(f.start, size - 1), length = number(f.length, size);
    if (length === 0 || start + length > size) return invalid();
    return {
      start, length, input_length: number(f.input_length, length),
      character_mode: enumeration(f.character_mode, ['alpha', 'alpha_only', 'numeric_shift', 'numeric_only', 'katakana', 'digits_only', 'inhibited', 'signed_numeric']),
      bypass: boolean(f.bypass), hidden: boolean(f.hidden), modified: boolean(f.modified),
      word_wrap: boolean(f.word_wrap), either_active: boolean(f.either_active), exit_ready: boolean(f.exit_ready),
      dup_enabled: boolean(f.dup_enabled), auto_enter: boolean(f.auto_enter),
      field_exit_required: boolean(f.field_exit_required), requires_field_exit: boolean(f.requires_field_exit),
      adjust: f.adjust === null ? null : enumeration(f.adjust, ['mandatory_fill', 'right_zero', 'right_blank']),
      monocase: boolean(f.monocase), mandatory_enter: boolean(f.mandatory_enter),
      dbcs: enumeration(f.dbcs, ['none', 'only', 'pure', 'either', 'open']),
      continued: f.continued === null ? null : enumeration(f.continued, ['first', 'middle', 'last']),
      progression: f.progression === null ? null : number(f.progression, 65535),
      sequential_progression: boolean(f.sequential_progression),
      unicode_ccsid: f.unicode_ccsid === null ? null : number(f.unicode_ccsid, 65535),
      maximum_return_bytes: f.maximum_return_bytes === null ? null : number(f.maximum_return_bytes, 65535),
      self_check: f.self_check === null ? null : enumeration(f.self_check, ['mod10', 'mod11']),
    } satisfies NativeField;
  });
  const bar = (value: unknown): NativeBar => {
    const b = object(value);
    return {
      cells: array(b.cells).map(entry => {
        if (entry === null) return null;
        const c = object(entry);
        return {at: number(c.at, size - 1), click: boolean(c.click), drag: boolean(c.drag)};
      }),
    };
  };
  const label = (value: unknown): [number, number] | null => {
    if (value === null) return null;
    const pair = array(value);
    if (pair.length !== 2) return invalid();
    return [number(pair[0], size - 1), number(pair[1], size)];
  };
  const grid: NativeGridEdge[] = array(row.grid).map(value => {
    const edge = array(value);
    if (edge.length !== 3) return invalid();
    const cell = number(edge[0], size - 1);
    const side = enumeration(edge[1], ['top', 'bottom', 'left', 'right']);
    let stroke: [number, number] | null = null;
    if (edge[2] !== null) {
      const s = array(edge[2]);
      if (s.length !== 2) return invalid();
      stroke = [number(s[0], 255), number(s[1], 255)];
    }
    return [cell, side, stroke];
  });
  const windows: NativeWindow[] = array(row.windows).map(value => {
    const w = object(value);
    return {
      origin: number(w.origin, size - 1), width: number(w.width, cols), depth: number(w.depth, rows),
      active: boolean(w.active), title: label(w.title), footer: label(w.footer),
    };
  });
  const selections: NativeSelection[] = array(row.selections).map(value => {
    const s = object(value);
    return {
      kind: enumeration(s.kind, ['single', 'multiple', 'menu', 'button']),
      choices: array(s.choices).map(entry => {
        const c = object(entry);
        return {
          origin: number(c.origin, size - 1), text_start: number(c.text_start, size - 1),
          text_length: number(c.text_length, size), available: boolean(c.available),
          selected: boolean(c.selected), focused: boolean(c.focused),
        };
      }),
      bar: s.bar === null || s.bar === undefined ? null : bar(s.bar),
    };
  });
  const scrollbars: NativeBar[] = array(row.scrollbars).map(bar);
  return {
    ccsid: number(row.ccsid, 65535),
    version: row.version, rows: rows as 24 | 27, cols: cols as 80 | 132, cells, cell_kinds, fields,
    cursor: row.cursor === null ? null : number(row.cursor, size - 1), caret_position: number(row.caret_position, size - 1),
    home: number(row.home, size - 1), cursor_input_only: boolean(row.cursor_input_only),
    command_attention: array(row.command_attention).map(value => {
      const key = number(value, 24); if (key === 0) return invalid(); return key;
    }),
    locked: boolean(row.locked), insert: boolean(row.insert), sysreq: boolean(row.sysreq),
    error_message: boolean(row.error_message), message_waiting: boolean(row.message_waiting),
    alarm_count: number(row.alarm_count, Number.MAX_SAFE_INTEGER),
    grid, windows, selections, scrollbars,
  };
}

/** Extract sanitized text from already-masked public cells without exposing hidden bytes. */
function publicText(view: NativeView, start: number, length: number): string {
  const end = Math.min(view.cells.length, start + length);
  let out = '';
  for (let i = start; i < end; i++) {
    const kind = view.cell_kinds[i];
    if (kind === 'trail') continue;
    out += kind === 'masked' ? ' ' : (view.cells[i]?.[0] ?? ' ');
  }
  return out.trimEnd();
}

const SIDE_MINOR: Record<NativeGridEdge[1], number> = {top: 0, bottom: 1, left: 2, right: 3};

/** Project native ENPTUI constructs into the existing Vue ScreenGrid overlay structures. */
function projectGui(view: NativeView, point: (position: number) => {row: number; col: number}): GuiConstructs | undefined {
  if (!view.grid.length && !view.windows.length && !view.selections.length && !view.scrollbars.length) return undefined;
  const gridLines: GuiGridLine[] = view.grid.map(([cell, side, stroke], index) => {
    const pos = point(cell);
    return {
      id: index + 1, minorType: SIDE_MINOR[side], row: pos.row, col: pos.col, width: 1, height: 1,
      lineStyle: stroke?.[1] ?? 0, color: stroke?.[0] ?? 0, value1: 1, value2: 0,
    };
  });
  const windows: GuiWindow[] = view.windows.map((w, index) => {
    const pos = point(w.origin);
    const titleSpan = w.title ?? w.footer;
    return {
      id: index + 1, row: pos.row, col: pos.col, width: w.width, height: w.depth,
      restrictCursor: false, current: w.active, pulldown: false,
      ...(titleSpan ? {title: {text: publicText(view, titleSpan[0], titleSpan[1]), align: 'center' as const, footer: w.title === null, cba: 0x20}} : {}),
    };
  });
  const selectionFields: GuiSelectionField[] = view.selections.map((s, index) => {
    const first = s.choices[0];
    const pos = first ? point(first.origin) : {row: 1, col: 1};
    const kind = s.kind === 'single' ? 'radio' : s.kind === 'multiple' ? 'checkbox' : s.kind === 'menu' ? 'menu' : 'pushbutton';
    return {
      id: index, row: pos.row, col: pos.col, kind, fieldType: 0, multiple: s.kind === 'multiple',
      choices: s.choices.map((c, ci) => ({
        index: ci, text: publicText(view, c.text_start, c.text_length),
        selected: c.selected, available: c.available,
      })),
    };
  });
  const scrollBars: GuiScrollBar[] = [];
  const pushBar = (id: number, bar: NativeBar) => {
    const present = bar.cells.filter((c): c is NativeBarCell => c !== null);
    if (present.length === 0) return;
    const first = point(present[0]!.at);
    const horizontal = present.length > 1 ? point(present[1]!.at).row === first.row : false;
    const thumbIndex = present.findIndex(c => c.drag);
    scrollBars.push({
      id, row: first.row, col: first.col, horizontal,
      total: bar.cells.length, sliderPos: thumbIndex >= 0 ? thumbIndex : 0, size: present.length,
    });
  };
  for (let i = 0; i < view.scrollbars.length; i++) {
    pushBar(i, view.scrollbars[i]!);
  }
  for (let i = 0; i < view.selections.length; i++) {
    const attached = view.selections[i]!.bar;
    if (attached) pushBar(view.scrollbars.length + i, attached);
  }
  return {gridLines, windows, selectionFields, scrollBars};
}

/** Project sanitized native publications into the existing ScreenGrid model; embedded field controls stay guarded. */
export function screenForVue(sessionId: string, view: NativeView): ScreenSnapshot {
  if (view.cursor === null || view.cells.some(cell => cell[1] === 4)
      || view.fields.some(field =>
        view.cell_kinds.slice(field.start, field.start + field.length).some(kind => ['attribute', 'control', 'unmappable'].includes(kind)))) {
    throw new NativeRequestError(0, 'UNSUPPORTED_VIEW');
  }
  const point = (position: number) => ({row: Math.floor(position / view.cols) + 1, col: position % view.cols + 1});
  const cells: Cell[][] = Array.from({length: view.rows}, (_, r) => view.cells.slice(r * view.cols, (r + 1) * view.cols).map((cell, column) => {
    const kind = view.cell_kinds[r * view.cols + column]!;
    return {
      char: cell[0] ?? ' ', color: COLORS[cell[2]]!,
      kind: kind === 'attribute' ? 'attr' : kind === 'shift_out' ? 'so' : kind === 'shift_in' ? 'si' : kind === 'trail' ? 'dbcs-tail' : kind === 'wide' ? 'dbcs-lead' : kind === 'unmappable' ? 'unmappable' : 'sbcs',
      nonDisplay: kind === 'masked', reverse: (cell[3] & 1) !== 0,
      underline: (cell[3] & 2) !== 0, blink: (cell[3] & 4) !== 0, columnSeparator: (cell[3] & 8) !== 0,
    };
  }));
  const ordered = [...view.fields].sort((a, b) => a.start - b.start);
  const fields: Field[] = ordered.map((field, i) => {
    // The native privacy union also includes saved/overlapping declarations, beyond the field's own attribute.
    const hidden = field.hidden || view.cell_kinds.slice(field.start, field.start + field.length).includes('masked');
    return {
    index: i + 1, ...point(field.start), length: field.length,
    protected: field.bypass, hidden,
    numeric: ['numeric_only', 'digits_only', 'signed_numeric'].includes(field.character_mode),
    ...(field.character_mode === 'signed_numeric' ? {signedNumeric: true} : {}),
    ...(field.character_mode === 'digits_only' ? {digitsOnly: true} : {}),
    ...(field.character_mode === 'alpha_only' ? {alphaOnly: true} : {}),
    ...(field.character_mode === 'inhibited' ? {keyboardInhibited: true} : {}),
    monocase: field.monocase, fieldExitRequired: field.field_exit_required,
    autoEnter: field.auto_enter, mandatoryEnter: field.mandatory_enter, dupEnable: field.dup_enabled,
    ...(field.adjust === null ? {} : {adjust: field.adjust === 'mandatory_fill' ? 'mandatory-fill' as const : field.adjust === 'right_zero' ? 'right-zero' as const : 'right-blank' as const}),
    ...(field.dbcs === 'none' ? {} : {dbcsType: field.dbcs}),
    ...(field.either_active ? {eitherDbcsOn: true} : {}),
    ...(field.word_wrap ? {wordWrap: true} : {}),
    ...(field.continued === null ? {} : {continued: field.continued}),
    ...(field.progression === null ? {} : {cursorProgression: field.progression}),
    ...(field.self_check === null ? {} : {selfCheck: field.self_check}),
    mdt: field.modified,
    value: hidden ? '' : (() => {
      if (field.word_wrap) {
        let out = '';
        for (let pos = field.start; pos < field.start + field.length; pos++) {
          const kind = view.cell_kinds[pos];
          if (kind === 'trail') continue;
          if (kind === 'null') out += rawSentinel(0);
          else out += view.cells[pos]?.[0] ?? ' ';
        }
        return out.replace(new RegExp(`[ ${rawSentinel(0)}]+$`), '');
      }
      let out = '';
      for (let pos = field.start; pos < field.start + field.length; pos++) {
        const kind = view.cell_kinds[pos];
        if (kind === 'trail') continue;
        if (kind === 'shift_out') out += SO_MARK;
        else if (kind === 'shift_in') out += SI_MARK;
        else out += view.cells[pos]?.[0] ?? ' ';
      }
      return out.replace(/ +$/, '');
    })(),
  }; });
  const gui = projectGui(view, point);
  const systemMessage = view.error_message ? publicText(view, (view.rows - 1) * view.cols, view.cols) : undefined;
  return {sessionId, rows: view.rows, cols: view.cols, cursor: point(view.caret_position), keyboardLocked: view.locked, cells, fields,
    home: point(view.home), caKeys: view.command_attention, cursorInputOnly: view.cursor_input_only,
    ...(gui ? {gui} : {}),
    ...(systemMessage !== undefined ? {systemMessage, systemMessageSeq: Number(view.version)} : {}),
    ...(view.message_waiting ? {messageWaiting: true} : {}), ...(view.sysreq ? {sysReqLine: true} : {}),
  };
}
