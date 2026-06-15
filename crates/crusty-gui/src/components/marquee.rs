//! A text line that scrolls (marquee) only when it overflows its container.
//!
//! Pure CSS can't detect overflow, so after render we measure `scroll_width`
//! vs `client_width` on the inner span; if it overflows we add the
//! `marquee--scroll` class and set `--shift` to the negative overflow distance,
//! which the CSS keyframes animate. Re-measures whenever `text` changes.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

#[component]
pub fn Marquee(
    /// The text to display (reactively tracked; re-measures on change).
    #[prop(into)]
    text: Signal<String>,
    /// Extra class(es) for the inner text element (e.g. `row__title`).
    #[prop(into, default = String::new())]
    class: String,
) -> impl IntoView {
    let outer: NodeRef<leptos::html::Div> = NodeRef::new();
    let inner: NodeRef<leptos::html::Span> = NodeRef::new();

    // After each render with the latest text, measure and toggle scrolling.
    Effect::new(move |_| {
        // Track the text so this re-runs when it changes.
        let _ = text.get();
        let (Some(outer_el), Some(inner_el)) = (outer.get(), inner.get()) else {
            return;
        };
        let outer_el: web_sys::HtmlElement = outer_el.unchecked_into();
        let inner_el: web_sys::HtmlElement = inner_el.unchecked_into();
        let container = outer_el.client_width();
        let content = inner_el.scroll_width();
        // Overflow distance in px (+ a small tail so the end isn't clipped).
        let overflow = content - container;
        if overflow > 4 {
            let _ = outer_el.set_attribute(
                "style",
                &format!("--shift: -{}px;", overflow + 8),
            );
            let _ = outer_el.class_list().add_1("marquee--scroll");
        } else {
            let _ = outer_el.class_list().remove_1("marquee--scroll");
            let _ = outer_el.remove_attribute("style");
        }
    });

    view! {
        <div class="marquee" node_ref=outer>
            <span class=format!("marquee__inner {class}") node_ref=inner>
                {move || text.get()}
            </span>
        </div>
    }
}
