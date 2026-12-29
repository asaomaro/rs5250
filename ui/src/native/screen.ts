/** Project sanitized native publications into the existing ScreenGrid props, without decoding host bytes. */
import type {
  Cell,
  Field,
  GuiConstructs,
  GuiGridLine,
  GuiScrollBar,
  GuiSelectionField,
  GuiWindow,
  GuiWindowBorder,
  GuiWindowBorderChars,
  ScreenSnapshot,
  ScreenColor,
} from '@ts5250/tn5250';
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
  dbcs_content?: boolean;
  continued: 'first' | 'middle' | 'last' | null;
  progression: number | null; sequential_progression: boolean;
  unicode_ccsid: number | null; maximum_return_bytes: number | null;
  self_check: 'mod10' | 'mod11' | null;
}
export type NativeGridEdge = [number, 'top' | 'bottom' | 'left' | 'right', [number, number] | null];
export interface NativeWindow {
  origin: number; width: number; depth: number; active: boolean;
  restrict_cursor?: boolean;
  pulldown?: boolean;
  border?: GuiWindowBorder | null;
  title: [number, number] | null;
  footer: [number, number] | null;
  title_align?: 'center' | 'left' | 'right';
  title_cba?: number;
  footer_align?: 'center' | 'left' | 'right';
  footer_cba?: number;
}
export interface NativeChoice {
  origin: number; text_start: number; text_length: number;
  available: boolean; selected: boolean; focused: boolean;
}
export interface NativeBarCell { at: number; click: boolean; drag: boolean; }
export interface NativeBar {
  cells: (NativeBarCell | null)[];
  axis?: 'horizontal' | 'vertical';
  total?: number;
  first?: number;
  thumb_offset?: number;
  thumb_length?: number;
}
export interface NativeSelection {
  kind: 'single' | 'multiple' | 'menu' | 'button';
  choices: NativeChoice[];
  bar: NativeBar | null;
}
export interface NativeErrorArea {
  row: number;
  start_col: number;
  width: number;
}
export interface NativeView {
  ccsid: number;
  katakana_variant?: 'katakana' | 'katakana-ex';
  reserved_by?: string | null;
  error_area?: NativeErrorArea | null;
  version: string; rows: 24 | 27; cols: 80 | 132;
  cells: [string | null, number, number, number][];
  cell_kinds: string[];
  raw_bytes?: (number | null)[];
  fields: NativeField[];
  cursor: number | null; caret_position: number; locked: boolean; insert: boolean;
  home: number; cursor_input_only: boolean; command_attention: number[];
  sysreq: boolean; error_message: boolean; message_waiting: boolean; alarm_count: number;
  has_mouse_definitions?: boolean;
  cleared?: boolean;
  restored?: boolean;
  grid: NativeGridEdge[]; windows: NativeWindow[]; selections: NativeSelection[]; scrollbars: NativeBar[];
}
export type NativeScreenSnapshot = ScreenSnapshot & {
  hasMouseDefinitions?: boolean;
};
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

const BORDER_EBCDIC_037: Record<number, string> = {
  0x40: ' ', 0x4a: '¢', 0x4b: '.', 0x4c: '<', 0x4d: '(', 0x4e: '+', 0x4f: '|',
  0x50: '&', 0x5a: '!', 0x5b: '$', 0x5c: '*', 0x5d: ')', 0x5e: ';', 0x5f: '¬',
  0x60: '-', 0x61: '/', 0x6b: ',', 0x6c: '%', 0x6d: '_', 0x6e: '>', 0x6f: '?',
  0x7a: ':', 0x7b: '#', 0x7c: '@', 0x7d: "'", 0x7e: '=', 0x7f: '"',
  0x81: 'a', 0x82: 'b', 0x83: 'c', 0x84: 'd', 0x85: 'e', 0x86: 'f', 0x87: 'g', 0x88: 'h', 0x89: 'i',
  0x91: 'j', 0x92: 'k', 0x93: 'l', 0x94: 'm', 0x95: 'n', 0x96: 'o', 0x97: 'p', 0x98: 'q', 0x99: 'r',
  0xa1: '~', 0xa2: 's', 0xa3: 't', 0xa4: 'u', 0xa5: 'v', 0xa6: 'w', 0xa7: 'x', 0xa8: 'y', 0xa9: 'z',
  0xc1: 'A', 0xc2: 'B', 0xc3: 'C', 0xc4: 'D', 0xc5: 'E', 0xc6: 'F', 0xc7: 'G', 0xc8: 'H', 0xc9: 'I',
  0xd1: 'J', 0xd2: 'K', 0xd3: 'L', 0xd4: 'M', 0xd5: 'N', 0xd6: 'O', 0xd7: 'P', 0xd8: 'Q', 0xd9: 'R',
  0xe2: 'S', 0xe3: 'T', 0xe4: 'U', 0xe5: 'V', 0xe6: 'W', 0xe7: 'X', 0xe8: 'Y', 0xe9: 'Z',
  0xf0: '0', 0xf1: '1', 0xf2: '2', 0xf3: '3', 0xf4: '4', 0xf5: '5', 0xf6: '6', 0xf7: '7', 0xf8: '8', 0xf9: '9',
};
const DEFAULT_BOX_CHARS = ['┌', '─', '┐', '│', '│', '└', '─', '┘'] as const;

function parseWindowBorder(value: unknown): GuiWindowBorder | null | undefined {
  if (value === undefined) return undefined;
  if (value === null) return null;
  const b = object(value);
  const cba = typeof b.cba === 'number' && Number.isSafeInteger(b.cba)
    ? (b.cba & 0xff)
    : typeof b.outer_attr === 'number' && Number.isSafeInteger(b.outer_attr)
      ? (b.outer_attr & 0xff)
      : 0x20;
  let chars: GuiWindowBorderChars | undefined;
  if (Array.isArray(b.chars) && b.chars.length === 8 && b.chars.every(v => typeof v === 'number' && Number.isSafeInteger(v) && v >= 0 && v <= 0xffff)) {
    const arr = b.chars as number[];
    // Default box-drawing sentinels are > 0xff; custom WDWBORDER characters are EBCDIC bytes <= 0xff.
    if (arr.some(v => v <= 0xff)) {
      const decode = (v: number, i: number): string =>
        v <= 0xff ? (BORDER_EBCDIC_037[v] ?? ' ') : DEFAULT_BOX_CHARS[i]!;
      chars = {
        ulbc: decode(arr[0]!, 0), tbc: decode(arr[1]!, 1), urbc: decode(arr[2]!, 2), lbc: decode(arr[3]!, 3),
        rbc: decode(arr[4]!, 4), llbc: decode(arr[5]!, 5), bbc: decode(arr[6]!, 6), lrbc: decode(arr[7]!, 7),
      };
    }
  } else if (b.chars && typeof b.chars === 'object' && !Array.isArray(b.chars)) {
    const c = b.chars as ObjectValue;
    if (
      typeof c.ulbc === 'string' && typeof c.tbc === 'string' && typeof c.urbc === 'string' &&
      typeof c.lbc === 'string' && typeof c.rbc === 'string' && typeof c.llbc === 'string' &&
      typeof c.bbc === 'string' && typeof c.lrbc === 'string'
    ) {
      chars = {
        ulbc: c.ulbc, tbc: c.tbc, urbc: c.urbc, lbc: c.lbc,
        rbc: c.rbc, llbc: c.llbc, bbc: c.bbc, lrbc: c.lrbc,
      };
    }
  }
  return chars ? {cba, chars} : {cba};
}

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
  let raw_bytes: (number | null)[] | undefined;
  if (row.raw_bytes !== undefined && row.raw_bytes !== null) {
    const rawArr = array(row.raw_bytes);
    if (rawArr.length === size) {
      raw_bytes = rawArr.map(entry => {
        if (entry === null || entry === undefined) return null;
        return number(entry, 255);
      });
    }
  }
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
      ...(typeof f.dbcs_content === 'boolean' ? {dbcs_content: f.dbcs_content} : {}),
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
    const out: NativeBar = {
      cells: array(b.cells).map(entry => {
        if (entry === null) return null;
        const c = object(entry);
        return {at: number(c.at, size - 1), click: boolean(c.click), drag: boolean(c.drag)};
      }),
    };
    if (b.axis === 'horizontal' || b.axis === 'vertical') out.axis = b.axis;
    if (typeof b.total === 'number' && Number.isSafeInteger(b.total) && b.total >= 0) out.total = b.total;
    if (typeof b.first === 'number' && Number.isSafeInteger(b.first) && b.first >= 0) out.first = b.first;
    if (typeof b.thumb_offset === 'number' && Number.isSafeInteger(b.thumb_offset) && b.thumb_offset >= 0) out.thumb_offset = b.thumb_offset;
    if (typeof b.thumb_length === 'number' && Number.isSafeInteger(b.thumb_length) && b.thumb_length >= 0) out.thumb_length = b.thumb_length;
    return out;
  };
  const label = (value: unknown): [number, number] | null => {
    if (value === null || value === undefined) return null;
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
    const border = parseWindowBorder(w.border);
    const out: NativeWindow = {
      origin: number(w.origin, size - 1), width: number(w.width, cols), depth: number(w.depth, rows),
      active: boolean(w.active), title: label(w.title), footer: label(w.footer),
    };
    const restrictCursor = typeof w.cursor_restricted === 'boolean'
      ? w.cursor_restricted
      : typeof w.restrict_cursor === 'boolean'
        ? w.restrict_cursor
        : undefined;
    if (restrictCursor !== undefined) out.restrict_cursor = restrictCursor;
    const pulldown = typeof w.pull_down === 'boolean'
      ? w.pull_down
      : typeof w.pulldown === 'boolean'
        ? w.pulldown
        : undefined;
    if (pulldown !== undefined) out.pulldown = pulldown;
    if (border !== undefined) out.border = border;
    if (w.title_align === 'center' || w.title_align === 'left' || w.title_align === 'right') out.title_align = w.title_align;
    if (typeof w.title_cba === 'number' && Number.isSafeInteger(w.title_cba)) out.title_cba = w.title_cba;
    if (w.footer_align === 'center' || w.footer_align === 'left' || w.footer_align === 'right') out.footer_align = w.footer_align;
    if (typeof w.footer_cba === 'number' && Number.isSafeInteger(w.footer_cba)) out.footer_cba = w.footer_cba;
    return out;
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
  let error_area: NativeErrorArea | null | undefined;
  if (row.error_area === null) {
    error_area = null;
  } else if (row.error_area !== undefined) {
    const ea = object(row.error_area);
    error_area = {
      row: number(ea.row, rows - 1),
      start_col: number(ea.start_col, cols - 1),
      width: number(ea.width, cols),
    };
  }
  return {
    ccsid: number(row.ccsid, 65535),
    ...(row.katakana_variant === 'katakana' || row.katakana_variant === 'katakana-ex' ? {katakana_variant: row.katakana_variant} : {}),
    ...(typeof row.reserved_by === 'string' || row.reserved_by === null ? {reserved_by: row.reserved_by} : {}),
    ...(error_area !== undefined ? {error_area} : {}),
    version: row.version, rows: rows as 24 | 27, cols: cols as 80 | 132, cells, cell_kinds,
    ...(raw_bytes !== undefined ? {raw_bytes} : {}),
    fields,
    cursor: row.cursor === null ? null : number(row.cursor, size - 1), caret_position: number(row.caret_position, size - 1),
    home: number(row.home, size - 1), cursor_input_only: boolean(row.cursor_input_only),
    command_attention: array(row.command_attention).map(value => {
      const key = number(value, 24); if (key === 0) return invalid(); return key;
    }),
    locked: boolean(row.locked), insert: boolean(row.insert), sysreq: boolean(row.sysreq),
    error_message: boolean(row.error_message), message_waiting: boolean(row.message_waiting),
    alarm_count: number(row.alarm_count, Number.MAX_SAFE_INTEGER),
    ...(typeof row.has_mouse_definitions === 'boolean' ? {has_mouse_definitions: row.has_mouse_definitions} : {}),
    ...(typeof row.cleared === 'boolean' ? {cleared: row.cleared} : {}),
    ...(typeof row.restored === 'boolean' ? {restored: row.restored} : {}),
    grid, windows, selections, scrollbars,
  };
}

/** Extract sanitized text from already-masked public cells without exposing hidden bytes. */
export function publicText(view: NativeView, start: number, length: number): string {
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
    const titleObj = w.title
      ? {text: publicText(view, w.title[0], w.title[1]), align: w.title_align ?? ('center' as const), footer: false, cba: w.title_cba ?? 0x20}
      : undefined;
    const footerObj = w.footer
      ? {text: publicText(view, w.footer[0], w.footer[1]), align: w.footer_align ?? ('center' as const), footer: true, cba: w.footer_cba ?? 0x20}
      : undefined;
    const primaryTitle = titleObj ?? footerObj;
    const win: GuiWindow & {footer?: typeof footerObj} = {
      id: index + 1, row: pos.row, col: pos.col, width: w.width, height: w.depth,
      restrictCursor: w.restrict_cursor ?? false,
      current: w.active,
      pulldown: w.pulldown ?? false,
      ...(w.border ? {border: w.border} : {}),
      ...(primaryTitle ? {title: primaryTitle} : {}),
      ...(titleObj && footerObj ? {footer: footerObj} : {}),
    };
    return win;
  });
  const selectionFields: GuiSelectionField[] = view.selections.map((s, index) => {
    const first = s.choices[0];
    const pos = first ? point(first.origin) : {row: 1, col: 1};
    const kind = s.kind === 'single' ? 'radio' : s.kind === 'multiple' ? 'checkbox' : s.kind === 'menu' ? 'menu' : 'pushbutton';
    return {
      id: index, row: pos.row, col: pos.col, kind, fieldType: 0, multiple: s.kind === 'multiple',
      choices: s.choices.map((c, ci) => ({
        index: ci,
        text: publicText(view, c.text_start, c.text_length),
        selected: c.selected,
        available: c.available,
        origin: point(c.origin),
        focused: c.focused,
      })),
    };
  });
  const scrollBars: GuiScrollBar[] = [];
  const pushBar = (id: number, bar: NativeBar) => {
    const present = bar.cells.filter((c): c is NativeBarCell => c !== null);
    if (present.length === 0) return;
    const first = point(present[0]!.at);
    const horizontal = bar.axis !== undefined
      ? bar.axis === 'horizontal'
      : (present.length > 1 ? point(present[1]!.at).row === first.row : false);
    const thumbIndex = present.findIndex(c => c.drag);
    scrollBars.push({
      id,
      row: first.row,
      col: first.col,
      horizontal,
      total: bar.total ?? bar.cells.length,
      sliderPos: bar.first ?? bar.thumb_offset ?? (thumbIndex >= 0 ? thumbIndex : 0),
      size: bar.cells.length,
      ...(bar.thumb_length !== undefined ? {thumbLength: bar.thumb_length} : {}),
      ...(bar.thumb_offset !== undefined ? {thumbOffset: bar.thumb_offset} : {}),
    } as GuiScrollBar);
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

/** Project sanitized native publications into the existing ScreenGrid model. */
export function screenForVue(sessionId: string, view: NativeView): NativeScreenSnapshot {
  if (view.cells.some(cell => cell[1] === 4)) {
    throw new NativeRequestError(0, 'UNSUPPORTED_VIEW');
  }
  const point = (position: number) => ({row: Math.floor(position / view.cols) + 1, col: position % view.cols + 1});
  const cells: Cell[][] = Array.from({length: view.rows}, (_, r) => view.cells.slice(r * view.cols, (r + 1) * view.cols).map((cell, column) => {
    const idx = r * view.cols + column;
    const kind = view.cell_kinds[idx]!;
    const rawByte = view.raw_bytes?.[idx];
    const isAttr = kind === 'attribute';
    return {
      char: cell[0] ?? ' ',
      color: isAttr ? 'green' : COLORS[cell[2]]!,
      kind: isAttr ? 'attr' : kind === 'shift_out' ? 'so' : kind === 'shift_in' ? 'si' : kind === 'trail' ? 'dbcs-tail' : kind === 'wide' ? 'dbcs-lead' : kind === 'unmappable' ? 'unmappable' : 'sbcs',
      nonDisplay: kind === 'masked',
      reverse: !isAttr && (cell[3] & 1) !== 0,
      underline: !isAttr && (cell[3] & 2) !== 0,
      blink: !isAttr && (cell[3] & 4) !== 0,
      columnSeparator: !isAttr && (cell[3] & 8) !== 0,
      ...(typeof rawByte === 'number' && kind !== 'null' ? {rawByte} : {}),
    };
  }));
  const ordered = [...view.fields].sort((a, b) => a.start - b.start);
  const fields: Field[] = ordered.map((field, i) => {
    const fieldKinds = view.cell_kinds.slice(field.start, field.start + field.length);
    // The native privacy union also includes saved/overlapping declarations, beyond the field's own attribute.
    const hidden = field.hidden || fieldKinds.includes('masked');
    const dbcsContent = field.dbcs_content === true
      || (field.dbcs === 'none' && fieldKinds.some(k => k === 'shift_out' || k === 'shift_in' || k === 'wide'));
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
    ...(dbcsContent ? {dbcsContent: true} : {}),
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
  const systemMessage = view.error_message
    ? view.error_area
      ? publicText(view, view.error_area.row * view.cols + view.error_area.start_col, view.error_area.width)
      : publicText(view, (view.rows - 1) * view.cols, view.cols)
    : undefined;
  const systemMessageArea = view.error_area
    ? {row: view.error_area.row + 1, col: view.error_area.start_col + 1, width: view.error_area.width}
    : undefined;
  const cursor = view.cursor === null ? {row: 0, col: 0} : point(view.caret_position);
  return {sessionId, rows: view.rows, cols: view.cols, cursor, keyboardLocked: view.locked, cells, fields,
    home: point(view.home), caKeys: view.command_attention, cursorInputOnly: view.cursor_input_only,
    hasMouseDefinitions: Boolean(view.has_mouse_definitions),
    ...(view.cleared || view.restored ? {lastWrite: {cleared: Boolean(view.cleared), restored: Boolean(view.restored), cells: 0}} : {}),
    ...(gui ? {gui} : {}),
    ...(systemMessage !== undefined ? {systemMessage, systemMessageSeq: Number(view.version)} : {}),
    ...(systemMessageArea !== undefined ? {systemMessageArea} : {}),
    ...(view.message_waiting ? {messageWaiting: true} : {}), ...(view.sysreq ? {sysReqLine: true} : {}),
  };
}
