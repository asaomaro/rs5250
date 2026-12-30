import {describe, expect, it} from 'bun:test';
import {nativeView, screenForVue} from '../src/native/screen.js';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';

function makeView(overrides: Record<string, unknown> = {}) {
  const cells = Array.from({length: 24 * 80}, () => [null, 1, 0, 0]);
  const cell_kinds = Array(24 * 80).fill('null');
  return {
    ccsid: 930,
    version: '1',
    rows: 24,
    cols: 80,
    cells,
    cell_kinds,
    fields: [],
    cursor: 81,
    caret_position: 81,
    home: 81,
    cursor_input_only: false,
    command_attention: [],
    locked: false,
    insert: false,
    sysreq: false,
    error_message: false,
    message_waiting: false,
    alarm_count: 0,
    grid: [],
    windows: [],
    selections: [],
    scrollbars: [],
    ...overrides,
  };
}

describe('attribute cell suppression and DBCS copy projection', () => {
  it('suppresses underline/reverse/blink/columnSeparator on attribute marker cells', () => {
    const raw = makeView();
    // Row 2, col 1 (index 80) is an attribute cell with all style bits set (0x0F)
    raw.cell_kinds[80] = 'attribute';
    raw.cells[80] = [' ', 1, 2, 0x0f];
    // Row 2, col 2 (index 81) is an underlined glyph inside the input field
    raw.cell_kinds[81] = 'glyph';
    raw.cells[81] = ['A', 1, 0, 2];

    const snap = screenForVue('conn', nativeView(raw));
    const attrCell = snap.cells[1]![0]!;
    const glyphCell = snap.cells[1]![1]!;

    expect(attrCell.kind).toBe('attr');
    expect(attrCell.underline).toBe(false);
    expect(attrCell.reverse).toBe(false);
    expect(attrCell.blink).toBe(false);
    expect(attrCell.columnSeparator).toBe(false);

    expect(glyphCell.kind).toBe('sbcs');
    expect(glyphCell.underline).toBe(true);
  });

  it('marks dbcsContent on non-DBCS-typed fields containing SO/wide/SI (SEU source rows)', () => {
    const raw = makeView({
      fields: [{
        start: 81,
        length: 10,
        input_length: 10,
        character_mode: 'alpha',
        bypass: false,
        hidden: false,
        modified: false,
        word_wrap: false,
        either_active: false,
        exit_ready: false,
        dup_enabled: false,
        auto_enter: false,
        field_exit_required: false,
        requires_field_exit: false,
        adjust: null,
        monocase: false,
        mandatory_enter: false,
        dbcs: 'none',
        dbcs_content: true,
        continued: null,
        progression: null,
        sequential_progression: false,
        unicode_ccsid: null,
        maximum_return_bytes: null,
        self_check: null,
      }],
    });
    raw.cell_kinds[81] = 'shift_out';
    raw.cells[81] = [' ', 1, 0, 0];
    raw.cell_kinds[82] = 'wide';
    raw.cells[82] = ['あ', 2, 0, 0];
    raw.cell_kinds[83] = 'trail';
    raw.cells[83] = ['あ', 0, 0, 0];
    raw.cell_kinds[84] = 'shift_in';
    raw.cells[84] = [' ', 1, 0, 0];

    const snap = screenForVue('conn', nativeView(raw));
    expect(snap.fields[0]!.dbcsContent).toBe(true);
    expect(snap.cells[1]![1]!.kind).toBe('so');
    expect(snap.cells[1]![2]!.kind).toBe('dbcs-lead');
    expect(snap.cells[1]![2]!.char).toBe('あ');
    expect(snap.cells[1]![3]!.kind).toBe('dbcs-tail');
    expect(snap.cells[1]![4]!.kind).toBe('si');
  });

  it('keeps ScreenGrid DBCS copy guards (displayText on dbcsSelection and isDbcsEdit in copyViewOf)', () => {
    const src = readFileSync(join(import.meta.dir, '../src/components/ScreenGrid.vue'), 'utf8');
    expect(src).toContain('return ls < 0 ? undefined : { text: displayText(text), ls, le };');
    expect(src).toContain('function copyViewOf(f: Field): string {\n  if (f.hidden) return maskSafe(f, logicalValue(f));\n  if (isDbcsEdit(f)) {');
  });
});
