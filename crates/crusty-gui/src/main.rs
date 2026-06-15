//! Crusty frontend entry point (compiled to WASM by Trunk).

use crusty_gui_ui::App;

fn main() {
    // Surface Rust panics in the browser console for easier debugging.
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}
