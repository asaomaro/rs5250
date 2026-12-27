/** Existing Vue edit strings stay inside the UI. Native requests contain typed semantic cells. */
import {isAttrSentinel, isRawSentinel, sentinelByte, keepIndex} from '@ts5250/tn5250/browser';
import {DEAD_MARK, SI_MARK, SO_MARK, isWideForDbcs} from '@ts5250/tn5250/edit/fieldValidate';
import type {ScreenSnapshot} from '@ts5250/tn5250';
import type {SessionState} from '../stores/sessions.js';
import type {NativeView} from './screen.js';
import {NativeRequestError, type NativeAction, type NativeDraftValue, type NativeFieldDraft} from './api.js';

/** Convert one Vue field edit string into typed semantic cells for native TN5250 requests. */
export function buildNativeFieldDraft(
  view: NativeView,
  snapshot: ScreenSnapshot,
  fieldIndex: number,
  sourceText: string,
  options?: {
    completion?: {offset: number; key: 'exit' | 'plus' | 'minus'; before: string; after: string};
    textForCompletionCheck?: string;
    eitherDbcsOn?: boolean;
  }
): NativeFieldDraft {
  const field = snapshot.fields.find(f => f.index === fieldIndex);
  if (!field) throw new NativeRequestError(0, 'STALE_DISPLAY');
  const start = (field.row - 1) * view.cols + field.col - 1;
  const native = view.fields.find(candidate => candidate.start === start && candidate.length === field.length);
  if (!native || native.length !== field.length) throw new NativeRequestError(0, 'STALE_DISPLAY');
  const completion = options?.completion;
  if (completion && (completion.after !== options?.textForCompletionCheck || completion.offset < 0 || completion.offset > native.input_length)) {
    throw new NativeRequestError(0, 'UNSUPPORTED_EDIT');
  }
  const isDbcs = native.dbcs !== 'none' || Boolean(native.dbcs_content);
  const hasWireFraming = isDbcs && options?.textForCompletionCheck !== undefined && sourceText !== options.textForCompletionCheck;
  const eitherActive = native.dbcs === 'either' ? options?.eitherDbcsOn : undefined;
  const wideControl = native.dbcs === 'only' || native.dbcs === 'pure'
    || (native.dbcs === 'either' && (eitherActive ?? native.either_active));
  const wideCapable = isDbcs || native.unicode_ccsid !== null;
  const chars = [...(completion && !isDbcs ? completion.before : sourceText)];
  const edits: NativeFieldDraft['edits'] = [];
  let offset = 0;
  let logicalCount = 0;
  let completionOffset: number | undefined = completion && !isDbcs ? completion.offset : undefined;
  for (const ch of chars) {
    if (completion && isDbcs && completionOffset === undefined && logicalCount === completion.offset && !(hasWireFraming && ch === SI_MARK)) {
      completionOffset = offset;
    }
    let value: NativeDraftValue;
    let width = 1;
    let isShift = false;
    const keep = keepIndex(ch);
    if (keep) {
      width = keep.wide ? 2 : 1;
      value = {kind: 'retain', source: keep.idx, length: width};
    } else if (ch === SO_MARK) {
      value = {kind: 'shift_out'};
      isShift = true;
    } else if (ch === SI_MARK) {
      value = {kind: 'shift_in'};
      isShift = true;
    } else if (ch === DEAD_MARK || ch === '\0') {
      value = {kind: 'null'};
    } else if (isRawSentinel(ch)) {
      const byte = sentinelByte(ch);
      if (byte === 0) value = {kind: 'null'};
      else if (byte === 28) { value = {kind: 'dup'}; width = wideControl ? 2 : 1; }
      else if (byte === 30) { value = {kind: 'field_mark'}; width = wideControl ? 2 : 1; }
      else throw new NativeRequestError(0, 'UNSUPPORTED_EDIT');
    } else if (isAttrSentinel(ch)) {
      if (view.cell_kinds[start + offset] === 'attribute') {
        value = {kind: 'retain', source: offset, length: 1};
      } else {
        throw new NativeRequestError(0, 'UNSUPPORTED_EDIT');
      }
    } else {
      width = wideCapable && isWideForDbcs(ch) ? 2 : 1;
      const kind = view.cell_kinds[start + offset];
      const sameCell = width === 1
        ? (kind === 'glyph' && view.cells[start + offset]?.[0] === ch) || (kind === 'attribute' && ch === ' ')
        : kind === 'wide' && view.cell_kinds[start + offset + 1] === 'trail' && view.cells[start + offset]?.[0] === ch;
      if (sameCell) {
        // A host edit mask may contain literals or embedded attributes that are not valid newly typed characters.
        value = {kind: 'retain', source: offset, length: width};
      } else {
        value = {kind: 'character', character: ch};
      }
    }
    if (offset + width > native.input_length) throw new NativeRequestError(0, 'INVALID_DRAFT');
    edits.push({offset, value});
    offset += width;
    if (!(hasWireFraming && isShift)) logicalCount += 1;
  }
  if (completion && isDbcs && completionOffset === undefined) {
    completionOffset = Math.min(offset, native.input_length);
  }
  while (offset < native.input_length) {
    edits.push({offset, value: {kind: 'null'}});
    offset += 1;
  }
  return {
    start,
    length: native.length,
    edits,
    ...(completion === undefined ? {} : {completion: {offset: completionOffset ?? completion.offset, key: completion.key}}),
    ...(eitherActive === undefined ? {} : {either_active: eitherActive}),
  };
}

/** Convert Vue field edits (SBCS, DBCS O/E/J/G, continued, word-wrap, Unicode) into typed semantic cells. */
export function nativeDraft(state: Pick<SessionState, 'nativeView' | 'snapshot' | 'edits' | 'wire' | 'eitherDbcsOn' | 'nativeCompletions' | 'cursor'>, aid: string, cursor = state.cursor, carryFields = true): NativeAction {
  const view = state.nativeView, snapshot = state.snapshot;
  if (!view || !snapshot) throw new NativeRequestError(0, 'INVALID_STATE');
  const fields: NativeFieldDraft[] = [];
  for (const [index, text] of carryFields ? state.edits : []) {
    const completion = state.nativeCompletions?.get(index);
    const eitherDbcsOn = state.eitherDbcsOn?.get(index);
    const sourceText = state.wire?.get(index) ?? text;
    fields.push(buildNativeFieldDraft(view, snapshot, index, sourceText, {
      ...(completion === undefined ? {} : {completion}),
      textForCompletionCheck: text,
      ...(eitherDbcsOn === undefined ? {} : {eitherDbcsOn}),
    }));
  }
  fields.sort((a, b) => a.start - b.start);
  const effectiveCursor =
    cursor.row < 1 || cursor.col < 1
      ? {row: Math.floor(view.caret_position / view.cols) + 1, col: (view.caret_position % view.cols) + 1}
      : cursor;
  if (effectiveCursor.row < 1 || effectiveCursor.row > view.rows || effectiveCursor.col < 1 || effectiveCursor.col > view.cols) {
    throw new NativeRequestError(0, 'INVALID_CURSOR');
  }
  const position = (effectiveCursor.row - 1) * view.cols + effectiveCursor.col - 1;
  return {type: 'commit_draft', fields, cursor: position, aid};
}
