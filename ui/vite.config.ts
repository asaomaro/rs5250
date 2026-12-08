import {defineConfig} from 'vite';
import vue from '@vitejs/plugin-vue';
import {fileURLToPath} from 'node:url';

// Keep the original browser helpers; server/type-only modules cannot become runtime dependencies.
const browser = (path: string) => fileURLToPath(new URL(`./browser/${path}.ts`, import.meta.url));
export default defineConfig({
  plugins: [vue()],
  cacheDir: '.cache/vite',
  resolve: {alias: [
    {find: '@ts5250/base', replacement: browser('base/index')},
    ...['ebcdic', 'scs', 'tn5250'].map(name => ({
      find: new RegExp(`^@ts5250/${name}/(.+)$`),
      replacement: fileURLToPath(new URL(`./browser/${name}/$1.ts`, import.meta.url)),
    })),
  ]},
  build: {rollupOptions: {input: {main: 'index.html', embed: 'embed.html'}}},
});
