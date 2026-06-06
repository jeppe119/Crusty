// Pure SPA for Tauri: disable SSR. Do NOT set `prerender = true` — it triggers
// build-time SSG where Tauri APIs are unavailable. `ssr = false` alone yields the
// client-rendered SPA that adapter-static serves via the index.html fallback.
export const ssr = false;
