import {describe, expect, it} from 'bun:test';
import {SI_MARK, SO_MARK} from '@ts5250/tn5250/edit/fieldValidate';
import {nativeDraft} from '../src/native/draft.js';
import {screenForVue, type NativeView} from '../src/native/screen.js';
import {NativeRequestError} from '../src/native/api.js';

function state() {
  const view: NativeView = {ccsid: 37, version: '7', rows: 24, cols: 80,
    cells: Array.from({length: 1920}, () => [null, 1, 0, 0]), cell_kinds: Array(1920).fill('null'),
    cursor: 2, caret_position: 2, locked: false, insert: false, home: 2, cursor_input_only: false,
    command_attention: [], sysreq: false, error_message: false, message_waiting: false, alarm_count: 0,
    grid: [], windows: [], selections: [], scrollbars: [],
    fields: [{start: 2, length: 4, input_length: 4, character_mode: 'alpha', bypass: false, hidden: false,
      modified: false, word_wrap: false, either_active: false, exit_ready: false, dup_enabled: false,
      auto_enter: false, field_exit_required: false, requires_field_exit: true, adjust: 'right_zero',
      monocase: false, mandatory_enter: false, dbcs: 'none', continued: null, progression: null,
      sequential_progression: false, unicode_ccsid: null, maximum_return_bytes: null, self_check: null}],
  };
  return {nativeView: view, snapshot: screenForVue('fixture', view), edits: new Map([[1, '0012']]),
    cursor: {row: 1, col: 3}, nativeCompletions: new Map([[1, {
      before: '12', after: '0012', offset: 2, key: 'exit' as const,
    }]])};
}

describe('original Vue field completion sent as native semantics', () => {
  it('submits the pre-normalized draft and actual key so native right-adjust runs only once', () => {
    const action = nativeDraft(state(), 'Enter');
    if (action.type !== 'commit_draft') throw new Error('wrong intent');
    expect(action.fields[0]!.completion).toEqual({key: 'exit', offset: 2});
    expect(action.fields[0]!.edits.map(edit => edit.value)).toEqual([
      {kind: 'character', character: '1'}, {kind: 'character', character: '2'},
      {kind: 'null'}, {kind: 'null'},
    ]);
  });
  it('rejects a completion whose displayed result was subsequently edited', () => {
    const value = state(); value.edits.set(1, '0013');
    expect(() => nativeDraft(value, 'Enter')).toThrow(NativeRequestError);
  });
  it('submits virtual-end completion at input_length and rejects offsets past the end', () => {
    const full = state();
    full.edits.set(1, '1234');
    full.nativeCompletions.set(1, {before: '1234', after: '1234', offset: 4, key: 'exit'});
    const action = nativeDraft(full, 'Enter');
    if (action.type !== 'commit_draft') throw new Error('wrong intent');
    expect(action.fields[0]!.completion).toEqual({key: 'exit', offset: 4});
    const past = state();
    past.nativeCompletions.get(1)!.offset = 5;
    expect(() => nativeDraft(past, 'Enter')).toThrow(NativeRequestError);
  });
  it('converts DBCS Open SO/wide/SI edits into typed semantic cells with width-2 offsets', () => {
    const value = state();
    value.nativeView.ccsid = 939;
    value.nativeView.fields[0]!.length = 6;
    value.nativeView.fields[0]!.input_length = 6;
    value.nativeView.fields[0]!.dbcs = 'open';
    value.snapshot = screenForVue('fixture', value.nativeView);
    value.nativeCompletions.clear();
    value.edits.set(1, SO_MARK + 'あ' + SI_MARK + 'A');
    const action = nativeDraft(value, 'Enter');
    if (action.type !== 'commit_draft') throw new Error('wrong intent');
    expect(action.fields[0]!.edits).toEqual([
      {offset: 0, value: {kind: 'shift_out'}},
      {offset: 1, value: {kind: 'character', character: 'あ'}},
      {offset: 3, value: {kind: 'shift_in'}},
      {offset: 4, value: {kind: 'character', character: 'A'}},
      {offset: 5, value: {kind: 'null'}},
    ]);
  });
});
