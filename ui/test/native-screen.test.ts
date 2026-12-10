import {describe, expect, it} from 'bun:test';
import {nativeView, screenForVue, type NativeView, type NativeField} from '../src/native/screen.js';
import {NativeRequestError} from '../src/native/api.js';

function field(start: number): NativeField {
  return {start, length: 4, input_length: 4, character_mode: 'alpha', bypass: false, hidden: false, modified: false,
    word_wrap: false, either_active: false, exit_ready: false,
    dup_enabled: false, auto_enter: false, field_exit_required: false, requires_field_exit: false,
    adjust: null, monocase: false, mandatory_enter: false, dbcs: 'none', continued: null,
    progression: null, sequential_progression: false, unicode_ccsid: null, maximum_return_bytes: null, self_check: null};
}
function view(): NativeView {
  const result: NativeView = {ccsid: 37, version: '7', rows: 24, cols: 80,
    cells: Array.from({length: 24 * 80}, () => [null, 1, 0, 0]), cell_kinds: Array(24 * 80).fill('null'), fields: [field(2), field(8)],
    cursor: 2, caret_position: 2, locked: false, insert: false, home: 2, cursor_input_only: true, command_attention: [3, 9, 24],
    sysreq: false, error_message: false, message_waiting: true, alarm_count: 0, grid: [], windows: [], selections: [], scrollbars: []};
  result.cells[2] = ['A', 1, 2, 3]; result.cell_kinds[2] = 'glyph';
  return result;
}

describe('native screen projection for the existing Vue component', () => {
  it('keeps native geometry, field identity, colors and navigation metadata', () => {
    const native = nativeView(view());
    native.fields[0]!.character_mode = 'numeric_shift';
    const screen = screenForVue('connection', native);
    expect(screen.cells).toHaveLength(24);
    expect(screen.cells[0]).toHaveLength(80);
    expect(screen.cells[0]![2]).toMatchObject({char: 'A', color: 'red', reverse: true, underline: true});
    expect(screen.fields[0]).toMatchObject({index: 1, row: 1, col: 3, length: 4, value: 'A', numeric: false});
    expect(screen.home).toEqual({row: 1, col: 3});
    expect(screen.caKeys).toEqual([3, 9, 24]);
    expect(screen.cursorInputOnly).toBe(true);
    expect(screen.messageWaiting).toBe(true);
  });
  it('masks the entire editable field if any part belongs to the native privacy union', () => {
    const native = view();
    native.cell_kinds[3] = 'masked'; native.cells[3] = [' ', 1, 0, 0];
    const screen = screenForVue('connection', nativeView(native));
    expect(screen.fields[0]!.hidden).toBe(true);
    expect(screen.fields[0]!.value).toBe('');
    expect(screen.cells[0]![3]!.nonDisplay).toBe(true);
  });
  it('rejects malformed geometry/kinds and explicitly refuses layouts not wired yet', () => {
    expect(() => nativeView({...view(), cells: []})).toThrow(NativeRequestError);
    const bad = view(); bad.cell_kinds[0] = 'unknown';
    expect(() => nativeView(bad)).toThrow(NativeRequestError);
    const embedded = view(); embedded.cell_kinds[2] = 'attribute';
    try { screenForVue('connection', nativeView(embedded)); throw new Error('expected refusal'); }
    catch (error) { expect((error as NativeRequestError).code).toBe('UNSUPPORTED_VIEW'); }
  });
  it('projects native ENPTUI grid/window/selection/scrollbar and host error_message', () => {
    const native = view();
    native.error_message = true;
    native.cells[23 * 80] = ['E', 1, 2, 0]; native.cell_kinds[23 * 80] = 'glyph';
    native.cells[23 * 80 + 1] = ['R', 1, 2, 0]; native.cell_kinds[23 * 80 + 1] = 'glyph';
    native.grid = [[0, 'top', [0x82, 0x01]]];
    native.windows = [{origin: 82, width: 20, depth: 5, active: true, title: [2, 1], footer: null}];
    native.selections = [{kind: 'single', choices: [{origin: 162, text_start: 2, text_length: 1, available: true, selected: true, focused: true}], bar: null}];
    native.scrollbars = [{cells: [{at: 100, click: true, drag: false}, {at: 180, click: false, drag: true}]}];
    const screen = screenForVue('connection', nativeView(native));
    expect(screen.systemMessage).toBe('ER');
    expect(screen.systemMessageSeq).toBe(7);
    expect(screen.gui?.gridLines).toHaveLength(1);
    expect(screen.gui?.windows[0]).toMatchObject({row: 2, col: 3, width: 20, height: 5, current: true});
    expect(screen.gui?.windows[0]?.title?.text).toBe('A');
    expect(screen.gui?.selectionFields[0]).toMatchObject({id: 0, kind: 'radio', multiple: false});
    expect(screen.gui?.selectionFields[0]?.choices[0]).toMatchObject({index: 0, text: 'A', selected: true, available: true});
    expect(screen.gui?.scrollBars[0]).toMatchObject({horizontal: false, total: 2, sliderPos: 1});
  });
});
