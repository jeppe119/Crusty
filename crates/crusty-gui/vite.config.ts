import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import { svelteTesting } from '@testing-library/svelte/vite';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  // tailwindcss() must come after sveltekit(); svelteTesting() adds the `browser`
  // resolve condition + auto-cleanup for Svelte 5 component tests under jsdom.
  plugins: [sveltekit(), tailwindcss(), svelteTesting()],

  // Tauri expects a fixed dev port and should not clear the terminal (so Rust
  // logs stay visible alongside Vite's).
  server: {
    port: 5173,
    strictPort: true,
  },
  clearScreen: false,

  test: {
    environment: 'jsdom',
    setupFiles: ['./vitest-setup.ts'],
  },
});
