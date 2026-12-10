import {describe, expect, it} from 'bun:test';
import {createHash} from 'node:crypto';
import {existsSync, readdirSync, readFileSync} from 'node:fs';
import {join, resolve} from 'node:path';

const root = resolve(import.meta.dir, '../..');
const uiRoot = resolve(import.meta.dir, '..');

function sha256(path: string): string {
  return createHash('sha256').update(readFileSync(path)).digest('hex');
}

describe('reused Vue provenance, appearance assets, and Node-free bundle', () => {
  it('matches provenance.json sha256 for every tracked source file and keeps styles/fonts intact', () => {
    const provenance = JSON.parse(readFileSync(join(uiRoot, 'provenance.json'), 'utf8')) as {
      source_revision: string;
      files: {target: string; kind: string; sha256: string; current_sha256?: string; change?: string}[];
    };
    expect(provenance.source_revision).toBe('c4b69ea4dd84aedf6a016b81a8656806d6867157');
    expect(provenance.files.length).toBeGreaterThanOrEqual(160);
    for (const entry of provenance.files) {
      const full = join(root, entry.target);
      expect(existsSync(full)).toBe(true);
      const actual = sha256(full);
      const expected = entry.kind === 'source_adapted' ? entry.current_sha256 : entry.sha256;
      expect(actual).toBe(expected!);
      if (entry.kind === 'source_adapted') expect(typeof entry.change).toBe('string');
    }
    // Original styles.css and bundled IBM Plex Mono fonts stay byte-identical to upstream.
    const styles = provenance.files.find(f => f.target === 'ui/src/styles.css');
    expect(styles?.kind).toBe('source_copy');
    const fonts = provenance.files.filter(f => f.target.endsWith('.woff2'));
    expect(fonts).toHaveLength(2);
    for (const font of fonts) expect(font.kind).toBe('source_copy');
  });

  it('produces dist assets with original fonts/CSS and without Node.js builtin imports', () => {
    const dist = join(uiRoot, 'dist');
    expect(existsSync(join(dist, 'index.html'))).toBe(true);
    expect(existsSync(join(dist, 'embed.html'))).toBe(true);
    const assets = readdirSync(join(dist, 'assets'));
    expect(assets.some(name => name.endsWith('.woff2'))).toBe(true);
    expect(assets.some(name => name.endsWith('.css'))).toBe(true);
    const scripts = assets.filter(name => name.endsWith('.js'));
    expect(scripts.length).toBeGreaterThanOrEqual(2);
    for (const file of scripts) {
      const content = readFileSync(join(dist, 'assets', file), 'utf8');
      expect(content).not.toMatch(/["']node:(net|tls|fs|child_process|os|path)["']/);
    }
  });
});
