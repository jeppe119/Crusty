//! Thin bindings to the Tauri 2 JavaScript API.
//!
//! `tauri.conf.json` sets `app.withGlobalTauri = true`, which exposes
//! `window.__TAURI__`. We bind only the pieces we need (`core.invoke`,
//! `event.listen`, and the `fs` plugin's `readTextFile`/`exists`/`watchImmediate`)
//! and wrap them in ergonomic async Rust helpers.
//!
//! Every binding is import-safe outside a Tauri webview: `tauri_invoke` is
//! `catch`-wrapped (rejects when `__TAURI__` is absent), and the higher-level
//! helpers surface that as `Err`, so the app degrades gracefully under a plain
//! browser (or were it ever run outside Tauri).

use serde::de::DeserializeOwned;
use serde::Serialize;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsValue;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["__TAURI__", "core"], js_name = invoke, catch)]
    async fn tauri_invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["__TAURI__", "event"], js_name = listen, catch)]
    async fn tauri_listen(event: &str, handler: &JsValue) -> Result<JsValue, JsValue>;

    // --- fs plugin (used by the matugen theme bridge) ---
    #[wasm_bindgen(js_namespace = ["__TAURI__", "fs"], js_name = readTextFile, catch)]
    async fn fs_read_text_file(path: &str, options: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["__TAURI__", "fs"], js_name = exists, catch)]
    async fn fs_exists(path: &str, options: JsValue) -> Result<JsValue, JsValue>;

    #[wasm_bindgen(js_namespace = ["__TAURI__", "fs"], js_name = watchImmediate, catch)]
    async fn fs_watch_immediate(
        path: &str,
        handler: &JsValue,
        options: JsValue,
    ) -> Result<JsValue, JsValue>;
}

/// `true` when running inside a Tauri webview (the global is present).
///
/// Used to short-circuit IPC in a plain-browser/dev context so the helpers
/// don't spam errors.
#[must_use]
pub fn is_tauri() -> bool {
    js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("__TAURI__"))
        .map(|v| !v.is_undefined() && !v.is_null())
        .unwrap_or(false)
}

/// Invoke a Tauri command, serializing `args` and deserializing the result.
pub async fn invoke<A, R>(cmd: &str, args: &A) -> Result<R, String>
where
    A: Serialize,
    R: DeserializeOwned,
{
    let args = serde_wasm_bindgen::to_value(args).map_err(|e| format!("serialize args: {e}"))?;
    match tauri_invoke(cmd, args).await {
        Ok(v) => serde_wasm_bindgen::from_value(v).map_err(|e| format!("deserialize result: {e}")),
        Err(e) => Err(format_js_err(cmd, &e)),
    }
}

/// Invoke a Tauri command that takes no arguments.
pub async fn invoke_no_args<R>(cmd: &str) -> Result<R, String>
where
    R: DeserializeOwned,
{
    invoke(cmd, &serde_json::json!({})).await
}

/// Invoke a fire-and-forget command (no meaningful return). Errors are returned
/// so the caller can log them in dev.
pub async fn invoke_unit<A>(cmd: &str, args: &A) -> Result<(), String>
where
    A: Serialize,
{
    let args = serde_wasm_bindgen::to_value(args).map_err(|e| format!("serialize args: {e}"))?;
    tauri_invoke(cmd, args)
        .await
        .map(|_| ())
        .map_err(|e| format_js_err(cmd, &e))
}

/// Format a JS-side invoke rejection into a display string. Tauri rejects
/// command errors as the raw error value (often a plain string), so prefer that.
fn format_js_err(cmd: &str, e: &JsValue) -> String {
    if let Some(s) = e.as_string() {
        return s;
    }
    format!("invoke `{cmd}` failed: {e:?}")
}

/// A handle that stops a Tauri event subscription when dropped or called.
///
/// Tauri's `listen` resolves to an `unlisten` JS function; we keep it and invoke
/// it on teardown. This is the dynamic mount/unmount model (unlike oxide3D's
/// permanent listeners) because Crusty re-creates its store on HMR and tears
/// listeners down in `dispose`.
pub struct Unlisten(Option<js_sys::Function>);

impl Unlisten {
    /// Explicitly stop listening (idempotent).
    pub fn stop(&mut self) {
        if let Some(f) = self.0.take() {
            let _ = f.call0(&JsValue::NULL);
        }
    }
}

impl Drop for Unlisten {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Subscribe to a Tauri event. The returned [`Unlisten`] stops the subscription
/// when dropped (or via [`Unlisten::stop`]).
///
/// Tauri wraps payloads as `{ event, id, payload }`; we extract `payload` and
/// deserialize it into `T`. The closure is kept alive by moving it into the
/// returned handle (via a boxed `Closure` stashed in a leaked slot is avoided —
/// instead we `forget` the closure but tie the JS unlisten to the handle).
pub async fn listen<T, F>(event: &str, mut handler: F) -> Result<Unlisten, String>
where
    T: DeserializeOwned + 'static,
    F: FnMut(T) + 'static,
{
    let event_name = event.to_string();
    let closure = Closure::wrap(Box::new(move |raw: JsValue| {
        if let Ok(payload) = js_sys::Reflect::get(&raw, &JsValue::from_str("payload")) {
            match serde_wasm_bindgen::from_value::<T>(payload) {
                Ok(value) => handler(value),
                Err(e) => {
                    leptos::logging::warn!("event `{event_name}` payload deserialize failed: {e}");
                }
            }
        }
    }) as Box<dyn FnMut(JsValue)>);

    let result = tauri_listen(event, closure.as_ref()).await;
    // The JS listener holds a reference to the closure for the subscription's
    // lifetime; once we hand control to JS we must not drop the Rust closure
    // while the subscription is live, so leak it. The subscription itself is
    // cleanly stopped via the returned unlisten function.
    closure.forget();

    match result {
        Ok(unlisten) => {
            let func = unlisten.dyn_into::<js_sys::Function>().ok();
            Ok(Unlisten(func))
        }
        Err(e) => Err(format!("listen `{event}` failed: {e:?}")),
    }
}

// --- fs plugin helpers (matugen theme bridge) ---

/// `BaseDirectory.Config` numeric value (so paths resolve against `~/.config`,
/// i.e. `$XDG_CONFIG_HOME`). Verified against `@tauri-apps/api` 2.11 `path.d.ts`:
/// `Config = 3`. (NOT 13 — that is `AppConfig`, `~/.config/<bundle-id>/`, which
/// is where this previously, wrongly, looked for `crusty/theme.css`.)
const BASE_DIR_CONFIG: u32 = 3;

fn config_opts() -> JsValue {
    let obj = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &obj,
        &JsValue::from_str("baseDir"),
        &JsValue::from_f64(f64::from(BASE_DIR_CONFIG)),
    );
    obj.into()
}

/// Read a UTF-8 text file relative to `~/.config`. Errors when missing/denied.
pub async fn read_config_text(rel_path: &str) -> Result<String, String> {
    match fs_read_text_file(rel_path, config_opts()).await {
        Ok(v) => v
            .as_string()
            .ok_or_else(|| "readTextFile returned non-string".to_string()),
        Err(e) => Err(format!("readTextFile failed: {e:?}")),
    }
}

/// Whether a file relative to `~/.config` exists.
pub async fn config_exists(rel_path: &str) -> bool {
    match fs_exists(rel_path, config_opts()).await {
        Ok(v) => v.as_bool().unwrap_or(false),
        Err(_) => false,
    }
}

/// Watch a config-relative file; `on_change` fires on each change event. Returns
/// an [`Unlisten`]-style stopper (the fs plugin's `unwatch` function), or `Err`
/// if the path can't be watched (e.g. it doesn't exist yet).
pub async fn watch_config<F>(rel_path: &str, mut on_change: F) -> Result<Unlisten, String>
where
    F: FnMut() + 'static,
{
    let closure = Closure::wrap(Box::new(move |_ev: JsValue| on_change()) as Box<dyn FnMut(JsValue)>);
    let result = fs_watch_immediate(rel_path, closure.as_ref(), config_opts()).await;
    closure.forget();
    match result {
        Ok(stop) => Ok(Unlisten(stop.dyn_into::<js_sys::Function>().ok())),
        Err(e) => Err(format!("watch `{rel_path}` failed: {e:?}")),
    }
}
