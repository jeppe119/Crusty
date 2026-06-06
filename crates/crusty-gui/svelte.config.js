import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

/** @type {import('@sveltejs/kit').Config} */
const config = {
  preprocess: vitePreprocess(),
  kit: {
    // SPA mode for Tauri: no server, fallback to index.html for client routing.
    adapter: adapter({
      fallback: 'index.html',
    }),
  },
};

export default config;
