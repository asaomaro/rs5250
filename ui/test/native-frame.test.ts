import {describe, expect, it} from 'bun:test';
import {nativeFrame, screenFor3270, vtFrameForVue, type NativeFrame} from '../src/native/frame.js';
import {NativeRequestError} from '../src/native/api.js';

function blankFrame(rows = 24, cols = 80): NativeFrame {
  return {
    version: '3',
    rows,
    cols,
    cells: Array.from({length: rows * cols}, () => [null, 1, null, null, 0]),
    cursor: 2,
    input_masked: false,
    locked: false,
    insert: false,
    alternate: false,
  };
}

describe('TN3270 and VT VersionedFrame projection', () => {
  it('projects TN3270 FIELD/PROTECTED/HIDDEN flags, ANSI colors, wrap fields, and masks hidden contents', () => {
    const raw = blankFrame(24, 80);
    // Attribute at buffer end (1919) starts a field at (1, 1) with ANSI color 2 (green)
    raw.cells[1919] = [null, 1, null, null, 1 << 9];
    raw.cells[0] = ['W', 1, 2, null, 0];
    // Field 2: editable at col 3 (attr at pos 1), ANSI color 6 (turquoise), value "AB"
    raw.cells[1] = [null, 1, null, null, 1 << 9];
    raw.cells[2] = ['A', 1, 6, null, 0];
    raw.cells[3] = ['B', 1, 6, null, 0];
    // Field 3: hidden editable at col 8 (attr at pos 6)
    raw.cells[6] = [null, 1, null, null, 1 << 9];
    raw.cells[7] = ['S', 1, null, null, 1 << 8];
    raw.cells[8] = ['E', 1, null, null, 1 << 8];
    // Field 4: protected data cells (attr cell itself has PROTECTED=0, matching Rust projection)
    raw.cells[11] = [null, 1, null, null, 1 << 9];
    raw.cells[12] = ['P', 1, 7, null, 1 << 7];

    const screen = screenFor3270('s3270', nativeFrame(raw));
    expect(screen.rows).toBe(24);
    expect(screen.cols).toBe(80);
    expect(screen.cursor).toEqual({row: 1, col: 3});
    expect(screen.cells[0]![0]).toMatchObject({char: 'W', color: 'green'});
    expect(screen.cells[0]![2]).toMatchObject({char: 'A', color: 'turquoise'});
    expect(screen.fields.find(f => f.row === 1 && f.col === 1)).toMatchObject({length: 1, protected: false, value: 'W'});
    expect(screen.fields.find(f => f.row === 1 && f.col === 3)).toMatchObject({length: 4, protected: false, hidden: false, value: 'AB'});
    expect(screen.fields.find(f => f.row === 1 && f.col === 8)).toMatchObject({length: 4, protected: false, hidden: true, value: ''});
    expect(screen.cells[0]![7]).toMatchObject({char: ' ', nonDisplay: true});
    expect(screen.fields.find(f => f.row === 1 && f.col === 13)?.protected).toBe(true);
  });

  it('projects VT cells into WsVtFrame runs, preserving styles and width-2 HIDDEN padding', () => {
    const raw = blankFrame(24, 80);
    raw.input_version = 'vt-9';
    raw.cells[0] = ['H', 1, 2, null, 1 << 3]; // bold + indexed color 2
    raw.cells[1] = ['i', 1, 2, null, 1 << 3];
    raw.cells[2] = ['あ', 2, null, null, 1 << 8]; // width-2 hidden
    raw.cells[3] = [null, 0, null, null, 1 << 8]; // trail
    raw.cells[4] = ['Z', 1, null, null, 0];
    const vt = vtFrameForVue(nativeFrame(raw));
    expect(vt.rows).toBe(24);
    expect(vt.cols).toBe(80);
    expect(vt.cursor).toEqual({row: 0, col: 2, visible: true});
    expect(vt.lines[0]!.runs[0]!.text).toBe('Hi');
    expect(vt.styles[vt.lines[0]!.runs[0]!.s!]).toMatchObject({bold: true, fg: {kind: 'indexed', index: 2}});
    expect(vt.lines[0]!.runs[1]!.text).toBe('  ');
    expect(vt.styles[vt.lines[0]!.runs[1]!.s!]).toMatchObject({hidden: true});
    expect(vt.lines[0]!.runs[2]).toMatchObject({col: 4, text: 'Z'});
  });

  it('rejects malformed frames and invalid input_version tokens', () => {
    expect(() => nativeFrame({...blankFrame(), cells: []})).toThrow(NativeRequestError);
    expect(() => nativeFrame({...blankFrame(), input_version: 'bad'})).toThrow(NativeRequestError);
  });
});
