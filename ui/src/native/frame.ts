/** Project sanitized TN3270/VT VersionedFrame snapshots into existing Vue ScreenGrid and VtPane models. */
import type {Cell, Field, ScreenColor, ScreenSnapshot} from '@ts5250/tn5250';
import type {WsVtFrame, WsVtRun, WsVtStyle} from '@ts5250/server';
import {NativeRequestError} from './api.js';

export type NativeInk = number | [number, number, number] | null;
export type NativeFrameCell = [string | null, number, NativeInk, NativeInk, number];
export interface NativeFrame {
  version: string;
  input_version?: string;
  rows: number;
  cols: number;
  cells: NativeFrameCell[];
  cursor: number | null;
  input_masked: boolean;
  locked: boolean;
  insert: boolean;
  alternate: boolean;
}

const REVERSE = 1 << 0;
const UNDERLINE = 1 << 1;
const BLINK = 1 << 2;
const BOLD = 1 << 3;
const DIM = 1 << 4;
const ITALIC = 1 << 5;
const STRIKE = 1 << 6;
const PROTECTED = 1 << 7;
const HIDDEN = 1 << 8;
const FIELD = 1 << 9;

function invalid(): never { throw new NativeRequestError(0, 'INVALID_REPLY'); }
function object(value: unknown): Record<string, unknown> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return invalid();
  return value as Record<string, unknown>;
}
function integer(value: unknown, min: number, max: number): number {
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < min || value > max) return invalid();
  return value;
}
function boolean(value: unknown): boolean {
  if (typeof value !== 'boolean') return invalid();
  return value;
}
function ink(value: unknown): NativeInk {
  if (value === null || value === undefined) return null;
  if (typeof value === 'number') return integer(value, 0, 255);
  if (Array.isArray(value) && value.length === 3) {
    return [integer(value[0], 0, 255), integer(value[1], 0, 255), integer(value[2], 0, 255)];
  }
  return invalid();
}

/** Validate a TN3270 or VT VersionedFrame before projecting it into Vue state. */
export function nativeFrame(value: unknown): NativeFrame {
  const row = object(value);
  if (typeof row.version !== 'string' || !/^\d+$/.test(row.version)) return invalid();
  let inputVersion: string | undefined;
  if (row.input_version !== undefined && row.input_version !== null) {
    if (typeof row.input_version !== 'string' || !/^vt-\d+$/.test(row.input_version)) return invalid();
    inputVersion = row.input_version;
  }
  const rows = integer(row.rows, 1, 200), cols = integer(row.cols, 1, 400);
  const size = rows * cols;
  if (!Array.isArray(row.cells) || row.cells.length !== size) return invalid();
  const cells: NativeFrameCell[] = row.cells.map(entry => {
    if (!Array.isArray(entry) || entry.length !== 5) return invalid();
    const text = entry[0];
    if (text !== null && typeof text !== 'string') return invalid();
    const width = integer(entry[1], 0, 2);
    return [text, width, ink(entry[2]), ink(entry[3]), integer(entry[4], 0, 0xffff)];
  });
  const cursor = row.cursor === null ? null : integer(row.cursor, 0, size - 1);
  return {
    version: row.version,
    ...(inputVersion !== undefined ? {input_version: inputVersion} : {}),
    rows, cols, cells, cursor,
    input_masked: boolean(row.input_masked),
    locked: boolean(row.locked),
    insert: boolean(row.insert),
    alternate: boolean(row.alternate),
  };
}

const COLOR_3270: Record<number, ScreenColor> = {
  1: 'red', 2: 'green', 3: 'yellow', 4: 'blue', 5: 'pink', 6: 'turquoise', 7: 'white',
};

function colorFor3270(value: NativeInk): ScreenColor {
  return typeof value === 'number' ? (COLOR_3270[value] ?? 'green') : 'green';
}

/** Project a sanitized TN3270 VersionedFrame into ScreenGrid's ScreenSnapshot, keeping HIDDEN cells masked. */
export function screenFor3270(sessionId: string, frame: NativeFrame): ScreenSnapshot {
  if (!((frame.rows === 24 && frame.cols === 80) || (frame.rows === 27 && frame.cols === 132))) {
    throw new NativeRequestError(0, 'UNSUPPORTED_VIEW');
  }
  const size = frame.rows * frame.cols;
  const point = (pos: number) => ({row: Math.floor(pos / frame.cols) + 1, col: pos % frame.cols + 1});
  const cells: Cell[][] = Array.from({length: frame.rows}, (_, r) =>
    frame.cells.slice(r * frame.cols, (r + 1) * frame.cols).map(cell => {
      const flags = cell[4];
      const hidden = (flags & HIDDEN) !== 0;
      const isFieldAttr = (flags & FIELD) !== 0;
      const width = cell[1];
      return {
        char: hidden || isFieldAttr ? ' ' : (cell[0] ?? ' '),
        color: colorFor3270(cell[2]),
        kind: isFieldAttr ? 'attr' : width === 2 ? 'dbcs-lead' : width === 0 ? 'dbcs-tail' : 'sbcs',
        nonDisplay: hidden,
        reverse: (flags & REVERSE) !== 0,
        underline: (flags & UNDERLINE) !== 0,
        blink: (flags & BLINK) !== 0,
        columnSeparator: false,
      };
    })
  );
  const attrPositions: number[] = [];
  for (let i = 0; i < size; i++) {
    if ((frame.cells[i]![4] & FIELD) !== 0) attrPositions.push(i);
  }
  const fields: Field[] = [];
  for (let idx = 0; idx < attrPositions.length; idx++) {
    const attrPos = attrPositions[idx]!;
    const start = (attrPos + 1) % size;
    const nextAttr = attrPositions[(idx + 1) % attrPositions.length]!;
    const length = nextAttr > attrPos ? nextAttr - attrPos - 1 : (size - attrPos - 1) + nextAttr;
    if (length <= 0) continue;
    const attrFlags = frame.cells[attrPos]![4];
    let isProtected = (attrFlags & PROTECTED) !== 0;
    let hidden = (attrFlags & HIDDEN) !== 0;
    let value = '';
    for (let k = 0; k < length; k++) {
      const c = frame.cells[(start + k) % size]!;
      if ((c[4] & PROTECTED) !== 0) isProtected = true;
      if ((c[4] & HIDDEN) !== 0) hidden = true;
      if (c[1] === 0) continue;
      value += c[0] ?? ' ';
    }
    fields.push({
      index: fields.length + 1,
      ...point(start),
      length,
      protected: isProtected,
      hidden,
      numeric: false,
      mdt: false,
      value: hidden ? '' : value.replace(/ +$/, ''),
    });
  }
  return {
    sessionId,
    rows: frame.rows as 24 | 27,
    cols: frame.cols as 80 | 132,
    cursor: point(frame.cursor ?? 0),
    keyboardLocked: frame.locked,
    cells,
    fields,
  };
}

function vtColor(value: NativeInk): NonNullable<WsVtStyle['fg']> | undefined {
  if (value === null) return undefined;
  if (typeof value === 'number') return {kind: 'indexed', index: value};
  return {kind: 'rgb', r: value[0], g: value[1], b: value[2]};
}

function cellVtStyle(cell: NativeFrameCell): WsVtStyle | undefined {
  const flags = cell[4];
  const fg = vtColor(cell[2]), bg = vtColor(cell[3]);
  const style: WsVtStyle = {};
  if (fg) style.fg = fg;
  if (bg) style.bg = bg;
  if ((flags & REVERSE) !== 0) style.reverse = true;
  if ((flags & UNDERLINE) !== 0) style.underline = true;
  if ((flags & BLINK) !== 0) style.blink = true;
  if ((flags & BOLD) !== 0) style.bold = true;
  if ((flags & DIM) !== 0) style.dim = true;
  if ((flags & ITALIC) !== 0) style.italic = true;
  if ((flags & STRIKE) !== 0) style.strike = true;
  if ((flags & HIDDEN) !== 0) style.hidden = true;
  return Object.keys(style).length > 0 ? style : undefined;
}

/** Project a sanitized VT VersionedFrame into VtPane's WsVtFrame runs, masking HIDDEN cells. */
export function vtFrameForVue(frame: NativeFrame): WsVtFrame {
  const styles: WsVtStyle[] = [];
  const styleMap = new Map<string, number>();
  const intern = (style: WsVtStyle | undefined): number | undefined => {
    if (!style) return undefined;
    const key = JSON.stringify(style);
    const existing = styleMap.get(key);
    if (existing !== undefined) return existing;
    const id = styles.length;
    styles.push(style);
    styleMap.set(key, id);
    return id;
  };
  const lines: {row: number; runs: WsVtRun[]}[] = [];
  for (let r = 0; r < frame.rows; r++) {
    const runs: WsVtRun[] = [];
    let current: {col: number; text: string; s?: number; end: number} | undefined;
    for (let c = 0; c < frame.cols; c++) {
      const cell = frame.cells[r * frame.cols + c]!;
      const width = cell[1];
      if (width === 0) continue;
      const hidden = (cell[4] & HIDDEN) !== 0;
      const text = hidden ? ' '.repeat(width) : (cell[0] ?? ' ');
      const s = intern(cellVtStyle(cell));
      if (text === ' ' && s === undefined) {
        if (current) { runs.push({col: current.col, text: current.text, ...(current.s !== undefined ? {s: current.s} : {})}); current = undefined; }
        continue;
      }
      if (current && current.end === c && current.s === s) {
        current.text += text;
        current.end = c + width;
      } else {
        if (current) runs.push({col: current.col, text: current.text, ...(current.s !== undefined ? {s: current.s} : {})});
        current = {col: c, text, ...(s !== undefined ? {s} : {}), end: c + width};
      }
    }
    if (current) runs.push({col: current.col, text: current.text, ...(current.s !== undefined ? {s: current.s} : {})});
    lines.push({row: r, runs});
  }
  const cursor = frame.cursor === null
    ? {row: 0, col: 0, visible: false}
    : {row: Math.floor(frame.cursor / frame.cols), col: frame.cursor % frame.cols, visible: true};
  return {
    rows: frame.rows,
    cols: frame.cols,
    cursor,
    alternate: frame.alternate,
    title: '',
    styles,
    lines,
  };
}
