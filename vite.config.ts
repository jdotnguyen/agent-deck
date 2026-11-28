import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [svelte()],
  test: {
    include: ['src/**/*.test.ts'],
  },
  // Keep Rust errors on screen when `tauri dev` runs Vite beside cargo.
  clearScreen: false,
  server: {
    // tauri.conf.json's devUrl points here.
    port: 1420,
    strictPort: true,
    watch: { ignored: ['**/src-tauri/**'] },
  },
  build: {
    // The only browser is the PC's WebView2.
    target: 'chrome120',
  },
});
