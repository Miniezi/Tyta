import {randomUUID} from 'node:crypto';
const build=randomUUID();
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { fileURLToPath } from 'node:url';
export default defineConfig({
  define:{__ORBITA_BUILD__:JSON.stringify(build)},
  plugins: [react(),{name:'orbita-version',
    transformIndexHtml(){return [{tag:'meta',attrs:{name:'orbita-build',content:build},injectTo:'head'}]},
    generateBundle(){this.emitFile({type:'asset',fileName:'version.json',source:JSON.stringify({build})})}
  }],
  resolve: { alias: { '@': fileURLToPath(new URL('.', import.meta.url)) } },
  server: { host: '127.0.0.1', strictPort: true, proxy: { '/api': 'http://127.0.0.1:8793' } },
  build: { outDir: 'dist', emptyOutDir: true },
});
