import {afterAll, describe, expect, it} from 'bun:test';

const original = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
const saved = new Map<string, string>([
  ['as400.keybindings', JSON.stringify({Enter: 'Clear'})],
  ['as400.view.settings', JSON.stringify({kana: true, sosi: 'full'})],
]);
const reads: string[] = [], writes: string[] = [];
Object.defineProperty(globalThis, 'localStorage', {configurable: true, value: {
  getItem(key: string) { reads.push(key); return saved.get(key) ?? null; },
  setItem(key: string, value: string) { writes.push(key); saved.set(key, value); },
}});
const {keybindingsStore, DEFAULT_BINDINGS} = await import('../src/stores/keybindings.js');
const {initViewSettings, viewSettings} = await import('../src/stores/viewSettings.js');
afterAll(() => {
  if (original) Object.defineProperty(globalThis, 'localStorage', original);
  else Reflect.deleteProperty(globalThis, 'localStorage');
});

describe('fresh native product preferences', () => {
  it('uses current defaults without reading or rewriting another product storage', () => {
    expect(keybindingsStore.bindings).toEqual(DEFAULT_BINDINGS);
    initViewSettings();
    expect(viewSettings.settings.kana).toBe('auto');
    expect(viewSettings.settings.sosi).toBe('none');
    expect(reads.every(key => key.startsWith('rs5250.'))).toBe(true);
    expect(writes).toEqual([]);
  });
  it('keeps deleted bindings deleted across a reload, without merging or version writes', () => {
    keybindingsStore.reset();
    keybindingsStore.remove('ctrl+Enter');
    keybindingsStore.reload();
    expect(keybindingsStore.bindings['ctrl+Enter']).toBeUndefined();
    expect(writes.every(key => key === 'rs5250.keybindings')).toBe(true);
    saved.set('rs5250.keybindings', '{}');
    keybindingsStore.reload();
    expect(Object.keys(keybindingsStore.bindings)).toEqual([]);
  });
  it('reloads current display preferences in the new namespace', () => {
    viewSettings.set('sosi', 'strong');
    initViewSettings();
    expect(viewSettings.settings.sosi).toBe('strong');
    expect(saved.get('as400.view.settings')).toBe(JSON.stringify({kana: true, sosi: 'full'}));
  });
});
